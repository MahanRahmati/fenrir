use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::ProviderModel;
use crate::network::{HttpClient, NetworkTimeouts};
use crate::provider_manager::provider::{
  Capability, ChatResponse, ChatStream, GeneratedImage, ImageFormat,
  ImageRequest, Model, Provider,
};
use crate::session_manager::Message;
use crate::skill_manager::SkillRegistry;
use crate::tool_manager::tool::ToolSpec;

pub const STABLE_DIFFUSION_CPP_PROVIDER_NAME: &str = "stable_diffusion_cpp";
const POLL_INTERVAL: Duration = Duration::from_millis(500);

struct Catalog {
  recipes: Vec<Recipe>,
  files: Vec<ModelFile>,
}

pub struct StableDiffusionCppProvider {
  name: String,
  api_key: Option<String>,
  models: Vec<Model>,
  client: HttpClient,
}

impl StableDiffusionCppProvider {
  pub fn new(
    url: String,
    api_key: Option<String>,
    models: Vec<ProviderModel>,
    timeouts: NetworkTimeouts,
  ) -> Self {
    let models: Vec<Model> = models
      .into_iter()
      .map(|m| Model {
        provider: STABLE_DIFFUSION_CPP_PROVIDER_NAME.to_string(),
        name: m.name,
        alias: m.alias,
        image_generation: true,
      })
      .collect();
    let client = HttpClient::new(url, timeouts);
    return Self {
      name: STABLE_DIFFUSION_CPP_PROVIDER_NAME.to_string(),
      api_key,
      models,
      client,
    };
  }

  fn build_headers(&self) -> Option<HashMap<String, String>> {
    let mut headers = HashMap::new();
    headers.insert("Content-Type".to_string(), "application/json".to_string());
    if let Some(api_key) = &self.api_key {
      headers.insert("Authorization".to_string(), format!("Bearer {api_key}"));
    }
    return Some(headers);
  }

  async fn fetch_catalog(&self) -> Result<Catalog> {
    let headers = self.build_headers();
    let recipes: RecipesResponse = self
      .client
      .get("/sdcpp/v1/recipes", headers.clone())
      .await
      .context("Failed to fetch stable-diffusion.cpp recipes")?;
    let files: ModelFilesResponse = self
      .client
      .get("/sdcpp/v1/model-files", headers)
      .await
      .context("Failed to fetch stable-diffusion.cpp model files")?;
    return Ok(Catalog {
      recipes: recipes.recipes,
      files: files.files,
    });
  }

  fn resolve_model(
    &self,
    model: &Model,
    catalog: &Catalog,
  ) -> Result<ModelSelection> {
    let Some(recipe) = catalog
      .recipes
      .iter()
      .find(|recipe| recipe.id == model.name)
    else {
      bail!(
        "Recipe '{}' is not available on the stable-diffusion.cpp server",
        model.name
      );
    };
    return resolve_selection(recipe, &catalog.files).with_context(|| {
      format!(
        "Cannot resolve image model '{}/{}'",
        STABLE_DIFFUSION_CPP_PROVIDER_NAME, model.name
      )
    });
  }

  async fn needs_selection(&self, desired: &ModelSelection) -> Result<bool> {
    let status: Value = self
      .client
      .get("/sdcpp/v1/models/status", self.build_headers())
      .await
      .context("Failed to read the stable-diffusion.cpp model status")?;
    let current = current_selection(&status);
    return Ok(!matches_current(current.as_ref(), desired));
  }

  async fn submit_job(&self, body: &NativeImageRequest) -> Result<String> {
    let response: JobSubmission = self
      .client
      .post(body, "/sdcpp/v1/img_gen", self.build_headers())
      .await
      .context("Failed to submit image generation job")?;
    return Ok(response.id);
  }

  async fn wait_for_job(&self, job_id: &str) -> Result<JobStatus> {
    loop {
      let endpoint = format!("/sdcpp/v1/jobs/{job_id}");
      let job: JobStatus = self
        .client
        .get(&endpoint, self.build_headers())
        .await
        .context("Failed to poll image generation job")?;

      match job.status.as_str() {
        "completed" => return Ok(job),
        "failed" => {
          let error = job.error.unwrap_or_default();
          bail!("Image generation failed: {}: {}", error.code, error.message);
        }
        "cancelled" => {
          let error = job.error.unwrap_or_default();
          bail!("Image generation was cancelled: {}", error.message);
        }
        _ => {}
      }

      tokio::time::sleep(POLL_INTERVAL).await;
    }
  }
}

#[async_trait::async_trait]
impl Provider for StableDiffusionCppProvider {
  fn name(&self) -> &str {
    return &self.name;
  }

  fn capabilities(&self) -> Vec<Capability> {
    return vec![Capability::ImageGeneration];
  }

  fn list_models(&self, capability: Capability) -> Vec<Model> {
    if capability != Capability::ImageGeneration {
      return Vec::new();
    }
    return self.models.clone();
  }

  async fn context_window(&self, _model: &str) -> Result<Option<u64>> {
    return Ok(None);
  }

  async fn chat(
    &self,
    _messages: &[Message],
    _tools: &[ToolSpec],
    _model: &str,
    _skills: Option<&SkillRegistry>,
    _cwd: &str,
  ) -> Result<ChatResponse> {
    bail!("Provider '{}' does not support chat", self.name());
  }

  async fn chat_stream(
    &self,
    _messages: &[Message],
    _tools: &[ToolSpec],
    _model: &str,
    _skills: Option<&SkillRegistry>,
    _cwd: &str,
  ) -> Result<ChatStream> {
    bail!("Provider '{}' does not support chat", self.name());
  }

  async fn generate_image(
    &self,
    model: &str,
    request: &ImageRequest,
  ) -> Result<Vec<GeneratedImage>> {
    if request.prompt.trim().is_empty() {
      bail!("Image prompt must not be empty");
    }
    let Some(configured) = self
      .models
      .iter()
      .find(|model_entry| model_entry.name == model)
    else {
      bail!(
        "Image model '{STABLE_DIFFUSION_CPP_PROVIDER_NAME}/{model}' is not configured"
      );
    };
    let catalog = self.fetch_catalog().await?;
    let selection = self.resolve_model(configured, &catalog)?;
    let selection_request = if self.needs_selection(&selection).await? {
      Some(selection)
    } else {
      None
    };
    let body = NativeImageRequest {
      prompt: request.prompt.clone(),
      width: request.width,
      height: request.height,
      batch_count: request.batch_count,
      output_format: request
        .output_format
        .map(|format| format.as_str().to_string()),
      model: selection_request,
    };
    let job_id = self.submit_job(&body).await?;
    let job = self.wait_for_job(&job_id).await?;
    let Some(result) = job.result else {
      bail!("Image generation job '{job_id}' finished without a result");
    };
    if result.images.is_empty() {
      bail!("Image generation job '{job_id}' returned no images");
    }
    let format = ImageFormat::from_name(&result.output_format)?;
    let mut images = Vec::new();
    for image in result.images {
      let bytes = STANDARD
        .decode(image.b64_json)
        .context("Server returned invalid base64 image data")?;
      images.push(GeneratedImage { bytes, format });
    }
    return Ok(images);
  }
}

#[derive(Serialize)]
struct NativeImageRequest {
  prompt: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  width: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  height: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  batch_count: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  output_format: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  model: Option<ModelSelection>,
}

#[derive(Deserialize)]
struct JobSubmission {
  id: String,
}

#[derive(Deserialize)]
struct JobStatus {
  status: String,
  #[serde(default)]
  result: Option<JobResult>,
  #[serde(default)]
  error: Option<JobError>,
}

#[derive(Deserialize)]
struct JobResult {
  output_format: String,
  #[serde(default)]
  images: Vec<JobImage>,
}

#[derive(Deserialize)]
struct JobImage {
  b64_json: String,
}

#[derive(Default, Deserialize)]
struct JobError {
  #[serde(default)]
  code: String,
  #[serde(default)]
  message: String,
}

#[derive(Debug, Deserialize)]
struct RecipesResponse {
  recipes: Vec<Recipe>,
}

#[derive(Debug, Clone, Deserialize)]
struct Recipe {
  id: String,
  #[serde(default)]
  slots: Vec<RecipeSlot>,
  #[serde(default)]
  required_any: Vec<Vec<String>>,
  #[serde(default)]
  models: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
struct RecipeSlot {
  id: String,
  #[serde(default)]
  label: Option<String>,
  #[serde(default)]
  required: bool,
  #[serde(default)]
  category: Option<String>,
  #[serde(default)]
  categories: Option<Vec<String>>,
}

impl RecipeSlot {
  fn categories(&self) -> Vec<&str> {
    if let Some(categories) = &self.categories {
      return categories.iter().map(String::as_str).collect();
    }
    return self.category.as_deref().into_iter().collect::<Vec<&str>>();
  }

  fn display_name(&self) -> &str {
    return self.label.as_deref().unwrap_or(&self.id);
  }
}

#[derive(Debug, Deserialize)]
struct ModelFilesResponse {
  files: Vec<ModelFile>,
}

#[derive(Debug, Clone, Deserialize)]
struct ModelFile {
  id: String,
  category: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ModelSelection {
  recipe: String,
  models: HashMap<String, String>,
}

fn resolve_selection(
  recipe: &Recipe,
  files: &[ModelFile],
) -> Result<ModelSelection> {
  let mut selected: HashMap<String, String> = HashMap::new();
  for slot in &recipe.slots {
    let categories = slot.categories();
    let chosen = recipe.models.get(&slot.id).cloned();
    if let Some(file_id) = chosen {
      validate_file(recipe, slot, &categories, files, &file_id)?;
      selected.insert(slot.id.clone(), file_id);
      continue;
    }
    if !slot.required {
      continue;
    }

    let candidates = compatible_files(&categories, files);
    match candidates.as_slice() {
      [] => {
        bail!(
          "Recipe '{}' requires '{}', but no compatible file was found in [{}]",
          recipe.id,
          slot.display_name(),
          categories.join(", ")
        );
      }
      [file] => {
        selected.insert(slot.id.clone(), file.id.clone());
      }
      _ => {
        let ids = candidates
          .iter()
          .map(|file| file.id.as_str())
          .collect::<Vec<&str>>()
          .join(", ");
        bail!(
          "Several files match '{}' for recipe '{}': {ids}",
          slot.display_name(),
          recipe.id
        );
      }
    }
  }

  for group in &recipe.required_any {
    if group.iter().any(|slot| selected.contains_key(slot)) {
      continue;
    }
    let mut ambiguous = Vec::new();
    let mut matches = false;
    for slot_id in group {
      let Some(slot) = recipe.slots.iter().find(|slot| &slot.id == slot_id)
      else {
        continue;
      };
      let categories = slot.categories();
      let candidates = compatible_files(&categories, files);
      match candidates.as_slice() {
        [] => {}
        [file] => {
          selected.insert(slot.id.clone(), file.id.clone());
          matches = true;
          break;
        }
        _ => {
          let ids = candidates
            .iter()
            .map(|file| file.id.as_str())
            .collect::<Vec<&str>>()
            .join(", ");
          ambiguous.push(format!("'{}': {ids}", slot.display_name()));
        }
      }
    }
    if !matches {
      if ambiguous.is_empty() {
        bail!(
          "Recipe '{}' requires one of [{}], but none is available",
          recipe.id,
          group.join(", ")
        );
      }
      bail!(
        "Several files match the optional components for recipe '{}': {}",
        recipe.id,
        ambiguous.join("; ")
      );
    }
  }

  return Ok(ModelSelection {
    recipe: recipe.id.clone(),
    models: selected,
  });
}

fn compatible_files<'a>(
  categories: &[&str],
  files: &'a [ModelFile],
) -> Vec<&'a ModelFile> {
  return files
    .iter()
    .filter(|file| categories.contains(&file.category.as_str()))
    .collect();
}

fn validate_file(
  recipe: &Recipe,
  slot: &RecipeSlot,
  categories: &[&str],
  files: &[ModelFile],
  file_id: &str,
) -> Result<()> {
  let Some(file) = files.iter().find(|file| file.id == file_id) else {
    bail!(
      "Component file '{file_id}' for '{}' is not in the server catalog",
      slot.id
    );
  };
  if !categories.contains(&file.category.as_str()) {
    bail!(
      "Component file '{file_id}' for recipe '{}' has category '{}', expected one of [{}]",
      recipe.id,
      file.category,
      categories.join(", ")
    );
  }
  return Ok(());
}

fn current_selection(status: &Value) -> Option<ModelSelection> {
  if status.get("state").and_then(Value::as_str) == Some("empty") {
    return None;
  }
  let recipe = match status.get("recipe")? {
    Value::String(id) => id.clone(),
    value => value.get("id")?.as_str()?.to_string(),
  };
  let values = status
    .get("models")
    .or_else(|| status.get("components"))?
    .as_object()?;
  let models: HashMap<String, String> = values
    .iter()
    .filter_map(|(slot, value)| {
      let file = value
        .as_str()
        .or_else(|| value.get("id").and_then(Value::as_str));
      return file.map(|file| (slot.clone(), file.to_string()));
    })
    .collect();
  if models.is_empty() {
    return None;
  }
  return Some(ModelSelection { recipe, models });
}

fn matches_current(
  current: Option<&ModelSelection>,
  desired: &ModelSelection,
) -> bool {
  let Some(current) = current else {
    return false;
  };
  return current.recipe == desired.recipe && current.models == desired.models;
}
