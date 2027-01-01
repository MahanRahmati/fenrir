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
  ImageProgress, ImageProgressReporter, ImageRequest, Model, Provider,
  SpeechRequest,
};
use crate::session_manager::Message;
use crate::skill_manager::SkillRegistry;
use crate::tool_manager::tool::ToolSpec;

pub const STABLE_DIFFUSION_CPP_PROVIDER_NAME: &str = "stable_diffusion_cpp";
const POLL_INTERVAL: Duration = Duration::from_millis(500);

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
        tts: m.tts,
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

  async fn fetch_recipes(&self) -> Result<Vec<Recipe>> {
    let response: RecipesResponse = self
      .client
      .get("/sdcpp/v1/recipes", self.build_headers())
      .await
      .context("Failed to fetch stable-diffusion.cpp recipes")?;
    return Ok(response.recipes);
  }

  fn resolve_model(
    &self,
    model: &Model,
    recipes: &[Recipe],
    has_reference_images: bool,
  ) -> Result<ModelSelection> {
    let Some(recipe) = recipes.iter().find(|recipe| recipe.id == model.name)
    else {
      bail!(
        "Recipe '{}' is not available on the stable-diffusion.cpp server",
        model.name
      );
    };
    if has_reference_images
      && !recipe
        .effective_features
        .get("ref_images")
        .copied()
        .unwrap_or(false)
    {
      bail!(
        "Recipe '{}' does not support reference images (ref_images)",
        model.name
      );
    }
    return Ok(ModelSelection {
      recipe: recipe.id.clone(),
      models: recipe.models.clone(),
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

  async fn wait_for_job(
    &self,
    job_id: &str,
    progress: Option<&ImageProgressReporter>,
  ) -> Result<JobStatus> {
    let mut last_progress = None;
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

      if let Some(reporter) = progress {
        let current = job.progress_label();
        let label = current.label();
        if last_progress.as_deref() != Some(label.as_str()) {
          reporter.report(current);
          last_progress = Some(label);
        }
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
    progress: Option<&ImageProgressReporter>,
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
    let recipes = self.fetch_recipes().await?;
    let selection = self.resolve_model(
      configured,
      &recipes,
      !request.reference_images.is_empty(),
    )?;
    let selection_request = if self.needs_selection(&selection).await? {
      Some(selection)
    } else {
      None
    };
    let ref_images = request
      .reference_images
      .iter()
      .map(|image| {
        format!(
          "data:{};base64,{}",
          image.media_type,
          STANDARD.encode(&image.bytes)
        )
      })
      .collect();
    let body = NativeImageRequest {
      prompt: request.prompt.clone(),
      width: request.width,
      height: request.height,
      batch_count: request.batch_count,
      output_format: request
        .output_format
        .map(|format| format.as_str().to_string()),
      ref_images,
      model: selection_request,
    };
    let job_id = self.submit_job(&body).await?;
    let job = self.wait_for_job(&job_id, progress).await?;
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

  async fn generate_speech(
    &self,
    _model: &str,
    _request: &SpeechRequest,
  ) -> Result<Vec<u8>> {
    bail!("Provider '{}' does not support TTS", self.name());
  }

  async fn unload_model(&self, _model: &str) -> Result<()> {
    bail!(
      "Provider '{}' does not support unloading models",
      self.name()
    );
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
  #[serde(skip_serializing_if = "Vec::is_empty")]
  ref_images: Vec<String>,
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
  queue_position: Option<u32>,
  #[serde(default)]
  progress: Option<JobProgress>,
  #[serde(default)]
  result: Option<JobResult>,
  #[serde(default)]
  error: Option<JobError>,
}

#[derive(Deserialize)]
struct JobProgress {
  #[serde(default)]
  stage: String,
  #[serde(default)]
  detail: String,
  #[serde(default)]
  completed: Option<u64>,
  #[serde(default)]
  total: Option<u64>,
  #[serde(default)]
  unit: Option<String>,
}

impl JobStatus {
  fn progress_label(&self) -> ImageProgress {
    return match &self.progress {
      Some(progress) => ImageProgress {
        stage: progress.stage.clone(),
        detail: progress.detail.clone(),
        completed: progress.completed,
        total: progress.total,
        unit: progress.unit.clone(),
        queue_position: self.queue_position,
      },
      None => ImageProgress {
        stage: self.status.clone(),
        detail: String::new(),
        completed: None,
        total: None,
        unit: None,
        queue_position: self.queue_position,
      },
    };
  }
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

#[derive(Debug, Deserialize)]
struct Recipe {
  id: String,
  #[serde(default)]
  models: HashMap<String, String>,
  #[serde(default)]
  effective_features: HashMap<String, bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ModelSelection {
  recipe: String,
  #[serde(default, skip_serializing_if = "HashMap::is_empty")]
  models: HashMap<String, String>,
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
