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
  ChatCompletionRequest, ChatCompletionResponse, ExtraBody, ExtraMetadata,
  ModelsResponse, build_headers, build_request, parse_context_window,
  parse_response, parse_sse_chunk,
};
use crate::session_manager::Message;
use crate::skill_manager::SkillRegistry;
use crate::tool_manager::tool::ToolSpec;
use crate::vlog;

pub const OPENROUTER_BASE_URL: &str = "https://openrouter.ai/api/v1";
pub const OPENROUTER_PROVIDER_NAME: &str = "open_router";

#[derive(Clone)]
pub struct OpenRouterProvider {
  name: String,
  api_key: Option<String>,
  models: Vec<Model>,
  client: HttpClient,
}

impl OpenRouterProvider {
  pub fn new(
    api_key: Option<String>,
    models: Vec<ProviderModel>,
    timeouts: NetworkTimeouts,
  ) -> Self {
    let models: Vec<Model> = models
      .into_iter()
      .map(|m| Model {
        provider: OPENROUTER_PROVIDER_NAME.to_string(),
        name: m.name,
        alias: m.alias,
        image_generation: m.image_generation,
        tts: m.tts,
      })
      .collect();
    let client = HttpClient::new(OPENROUTER_BASE_URL.to_string(), timeouts);
    return Self {
      name: OPENROUTER_PROVIDER_NAME.to_string(),
      api_key,
      models,
      client,
    };
  }

  fn build_headers(&self) -> Option<HashMap<String, String>> {
    let mut headers = build_headers(self.api_key.as_deref());
    headers.insert("X-Title".to_string(), "Fenrir".to_string());
    return Some(headers);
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
    return build_request(
      model,
      messages,
      tools,
      stream,
      Some(ExtraBody {
        metadata: Some(ExtraMetadata {
          source: "fenrir".to_string(),
        }),
      }),
      skills,
      cwd,
    )
    .await;
  }
}

#[async_trait::async_trait]
impl Provider for OpenRouterProvider {
  fn name(&self) -> &str {
    return &self.name;
  }

  fn capabilities(&self) -> Vec<Capability> {
    return vec![Capability::Chat];
  }

  fn list_models(&self, capability: Capability) -> Vec<Model> {
    if capability != Capability::Chat {
      return Vec::new();
    }
    return self.models.clone();
  }

  async fn context_window(&self, model: &str) -> Result<Option<u64>> {
    let headers = self.build_headers();
    let response: ModelsResponse = self
      .client
      .get("/models", headers)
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

    vlog!("Sending chat request to OpenRouter");

    let response: ChatCompletionResponse = self
      .client
      .post(&request, "/chat/completions", headers)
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

    vlog!("Sending streaming chat request to OpenRouter");

    let sse_stream = self
      .client
      .post_stream(&request, "/chat/completions", headers)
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
    _model: &str,
    _request: &ImageRequest,
    _progress: Option<&ImageProgressReporter>,
  ) -> Result<Vec<GeneratedImage>> {
    bail!(
      "Provider '{}' does not support image generation",
      self.name()
    );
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
