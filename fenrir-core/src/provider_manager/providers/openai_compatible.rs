use std::collections::HashMap;

use anyhow::{Context, Result, bail};
use futures::{StreamExt, future};

use crate::config::ProviderModel;
use crate::network::{HttpClient, NetworkTimeouts};
use crate::provider_manager::provider::{
  Capability, ChatResponse, ChatStream, GeneratedImage, ImageProgressReporter,
  ImageRequest, Model, Provider, SpeechRequest,
};
use crate::provider_manager::providers::openai_compatible_api::{
  ChatCompletionRequest, ChatCompletionResponse, ImageGenerationResponse,
  ModelsResponse, UnloadModelRequest, build_headers, build_image_edit_form,
  build_image_request, build_request, build_speech_request,
  parse_context_window, parse_image_response, parse_response, parse_sse_chunk,
};
use crate::session_manager::Message;
use crate::skill_manager::SkillRegistry;
use crate::tool_manager::tool::ToolSpec;
use crate::vlog;

#[derive(Clone)]
pub struct OpenAICompatibleProvider {
  name: String,
  api_key: Option<String>,
  models: Vec<Model>,
  client: HttpClient,
}

impl OpenAICompatibleProvider {
  pub fn new(
    url: String,
    name: String,
    api_key: Option<String>,
    models: Vec<ProviderModel>,
    timeouts: NetworkTimeouts,
  ) -> Self {
    let models: Vec<Model> = models
      .into_iter()
      .map(|m| Model {
        provider: name.clone(),
        name: m.name,
        alias: m.alias,
        image_generation: m.image_generation,
        tts: m.tts,
      })
      .collect();
    let client = HttpClient::new(url, timeouts);
    return Self {
      name,
      api_key,
      models,
      client,
    };
  }

  fn build_headers(&self) -> Option<HashMap<String, String>> {
    return Some(build_headers(self.api_key.as_deref()));
  }

  async fn build_request(
    &self,
    model: &str,
    messages: &[Message],
    tools: &[ToolSpec],
    stream: bool,
    skills: Option<&SkillRegistry>,
    cwd: &str,
  ) -> Result<ChatCompletionRequest> {
    return build_request(model, messages, tools, stream, None, skills, cwd)
      .await;
  }
}

#[async_trait::async_trait]
impl Provider for OpenAICompatibleProvider {
  fn name(&self) -> &str {
    return &self.name;
  }

  fn capabilities(&self) -> Vec<Capability> {
    let mut capabilities = vec![Capability::Chat];
    if self.models.iter().any(|model| model.image_generation) {
      capabilities.push(Capability::ImageGeneration);
    }
    if self.models.iter().any(|model| model.tts) {
      capabilities.push(Capability::Tts);
    }
    return capabilities;
  }

  fn list_models(&self, capability: Capability) -> Vec<Model> {
    return self
      .models
      .iter()
      .filter(|model| match capability {
        Capability::Chat => true,
        Capability::ImageGeneration => model.image_generation,
        Capability::Tts => model.tts,
      })
      .cloned()
      .collect();
  }

  async fn context_window(&self, model: &str) -> Result<Option<u64>> {
    let headers = self.build_headers();
    let response: ModelsResponse = self
      .client
      .get("/v1/models", headers)
      .await
      .context("Failed to fetch models")?;
    return Ok(parse_context_window(&response, model));
  }

  async fn chat(
    &self,
    messages: &[Message],
    tools: &[ToolSpec],
    model: &str,
    skills: Option<&SkillRegistry>,
    cwd: &str,
  ) -> Result<ChatResponse> {
    let request = self
      .build_request(model, messages, tools, false, skills, cwd)
      .await?;
    let headers = self.build_headers();

    vlog!("Sending chat request to open ai compatible server");

    let response: ChatCompletionResponse = self
      .client
      .post(&request, "/v1/chat/completions", headers)
      .await
      .context("Failed to send chat request")?;

    return parse_response(&response);
  }

  async fn chat_stream(
    &self,
    messages: &[Message],
    tools: &[ToolSpec],
    model: &str,
    skills: Option<&SkillRegistry>,
    cwd: &str,
  ) -> Result<ChatStream> {
    let request = self
      .build_request(model, messages, tools, true, skills, cwd)
      .await?;
    let headers = self.build_headers();

    vlog!("Sending streaming chat request to open ai compatible server");

    let sse_stream = self
      .client
      .post_stream(&request, "/v1/chat/completions", headers)
      .await
      .context("Failed to start chat stream")?;

    let mapped = sse_stream.filter_map(|chunk_result| {
      future::ready(match chunk_result {
        Ok(chunk) => parse_sse_chunk(chunk),
        Err(e) => Some(Err(e).context("Failed to read chat stream")),
      })
    });

    return Ok(Box::pin(mapped));
  }

  async fn generate_image(
    &self,
    model: &str,
    request: &ImageRequest,
    _progress: Option<&ImageProgressReporter>,
  ) -> Result<Vec<GeneratedImage>> {
    if request.prompt.trim().is_empty() {
      bail!("Image prompt must not be empty");
    }
    let headers = self.build_headers();
    let response: ImageGenerationResponse = if request
      .reference_images
      .is_empty()
    {
      let body = build_image_request(model, request);

      vlog!("Sending image generation request to open ai compatible server");

      self
        .client
        .post(&body, "/v1/images/generations", headers)
        .await
        .context("Failed to generate image")?
    } else {
      let form = build_image_edit_form(model, request)?;

      vlog!(
        "Sending image generation request with reference images to open ai compatible server"
      );

      self
        .client
        .post_multipart(form, "/v1/images/edits", headers)
        .await
        .context("Failed to generate image from reference images")?
    };

    return parse_image_response(response, &self.client, request.output_format)
      .await;
  }

  async fn generate_speech(
    &self,
    model: &str,
    request: &SpeechRequest,
  ) -> Result<Vec<u8>> {
    if request.input.trim().is_empty() {
      bail!("Speech input must not be empty");
    }
    let body = build_speech_request(model, request);
    let headers = self.build_headers();

    vlog!("Sending speech generation request to open ai compatible server");

    let bytes = self
      .client
      .post_bytes(&body, "/v1/audio/speech", headers)
      .await
      .context("Failed to generate speech")?;

    return Ok(bytes);
  }

  async fn unload_model(&self, model: &str) -> Result<()> {
    let body = UnloadModelRequest {
      model: model.to_string(),
    };
    let headers = self.build_headers();

    vlog!("Unloading model '{model}' from open ai compatible server");

    let _: serde_json::Value = self
      .client
      .post(&body, "/models/unload", headers)
      .await
      .context("Failed to unload model")?;

    return Ok(());
  }
}
