use std::pin::Pin;

use anyhow::{Result, bail};
use futures::Stream;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::session_manager::Message;
use crate::skill_manager::SkillRegistry;
use crate::tool_manager::tool::ToolSpec;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
  pub provider: String,
  pub name: String,
  pub alias: Option<String>,
  #[serde(default)]
  pub image_generation: bool,
  #[serde(default)]
  pub tts: bool,
}

impl Model {
  pub fn label(&self) -> String {
    return match self.alias.clone() {
      Some(a) => a,
      _ => self.name.clone(),
    };
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
  Chat,
  ImageGeneration,
  Tts,
}

impl Capability {
  pub fn as_str(self) -> &'static str {
    return match self {
      Capability::Chat => "chat",
      Capability::ImageGeneration => "image_generation",
      Capability::Tts => "tts",
    };
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
  Png,
  Jpeg,
  Webp,
}

impl ImageFormat {
  pub fn from_name(name: &str) -> Result<Self> {
    return match name.to_ascii_lowercase().as_str() {
      "png" => Ok(ImageFormat::Png),
      "jpg" | "jpeg" => Ok(ImageFormat::Jpeg),
      "webp" => Ok(ImageFormat::Webp),
      _ => bail!("Unsupported image format '{name}'"),
    };
  }

  pub fn as_str(self) -> &'static str {
    return match self {
      ImageFormat::Png => "png",
      ImageFormat::Jpeg => "jpeg",
      ImageFormat::Webp => "webp",
    };
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageInput {
  pub bytes: Vec<u8>,
  pub media_type: String,
  pub file_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct ImageRequest {
  pub prompt: String,
  pub width: Option<u32>,
  pub height: Option<u32>,
  pub batch_count: Option<u32>,
  pub output_format: Option<ImageFormat>,
  pub reference_images: Vec<ImageInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedImage {
  pub bytes: Vec<u8>,
  pub format: ImageFormat,
}

#[derive(Debug, Clone, Default)]
pub struct SpeechRequest {
  pub input: String,
  pub voice: Option<String>,
  pub lang: Option<String>,
  pub speed: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageProgress {
  pub stage: String,
  pub detail: String,
  pub completed: Option<u64>,
  pub total: Option<u64>,
  pub unit: Option<String>,
  pub queue_position: Option<u32>,
}

impl ImageProgress {
  pub fn generating() -> Self {
    return Self {
      stage: "generating image".to_string(),
      detail: String::new(),
      completed: None,
      total: None,
      unit: None,
      queue_position: None,
    };
  }

  pub fn label(&self) -> String {
    let mut label = self.stage.trim().replace('_', " ");
    if let Some(first) = label.get_mut(0..1) {
      first.make_ascii_uppercase();
    }
    if let Some(position) = self.queue_position.filter(|position| *position > 0)
    {
      label = format!("{label} (position {position})");
    }
    let progress = match (self.completed, self.total) {
      (Some(completed), Some(total)) => Some(format!("{completed}/{total}")),
      (Some(completed), None) => Some(completed.to_string()),
      _ => None,
    };
    if let Some(progress) = progress {
      label = format!("{label} {progress}");
      if let Some(unit) = self
        .unit
        .as_deref()
        .map(str::trim)
        .filter(|unit| !unit.is_empty())
      {
        label = format!("{label} {unit}");
      }
    }
    let detail = self.detail.trim().replace('_', " ");
    if !detail.is_empty() {
      label = format!("{label} {detail}");
    }
    return label;
  }
}

#[derive(Clone)]
pub struct ImageProgressReporter {
  sender: mpsc::UnboundedSender<ImageProgress>,
}

impl ImageProgressReporter {
  pub fn new(sender: mpsc::UnboundedSender<ImageProgress>) -> Self {
    return Self { sender };
  }

  pub fn report(&self, progress: ImageProgress) {
    let _ = self.sender.send(progress);
  }
}

pub struct ToolCall {
  pub id: String,
  pub name: String,
  pub arguments: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ChatUsage {
  pub prompt_tokens: u64,
}

pub struct ChatResponse {
  pub content: Option<String>,
  pub reasoning: Option<String>,
  pub tool_calls: Vec<ToolCall>,
  pub usage: Option<ChatUsage>,
}

pub struct ChatStreamDelta {
  pub content: Option<String>,
  pub reasoning: Option<String>,
  pub tool_calls: Vec<StreamToolCallDelta>,
  pub usage: Option<ChatUsage>,
}

pub struct StreamToolCallDelta {
  pub index: usize,
  pub id: Option<String>,
  pub name: Option<String>,
  pub arguments: Option<String>,
}

pub type ChatStream =
  Pin<Box<dyn Stream<Item = Result<ChatStreamDelta>> + Send>>;

#[async_trait::async_trait]
pub trait Provider: Send + Sync {
  fn name(&self) -> &str;
  fn capabilities(&self) -> Vec<Capability>;
  fn list_models(&self, capability: Capability) -> Vec<Model>;
  async fn context_window(&self, model: &str) -> Result<Option<u64>>;
  async fn chat(
    &self,
    messages: &[Message],
    tools: &[ToolSpec],
    model: &str,
    skills: Option<&SkillRegistry>,
    cwd: &str,
  ) -> Result<ChatResponse>;
  async fn chat_stream(
    &self,
    messages: &[Message],
    tools: &[ToolSpec],
    model: &str,
    skills: Option<&SkillRegistry>,
    cwd: &str,
  ) -> Result<ChatStream>;
  async fn generate_image(
    &self,
    model: &str,
    request: &ImageRequest,
    progress: Option<&ImageProgressReporter>,
  ) -> Result<Vec<GeneratedImage>>;
  async fn generate_speech(
    &self,
    model: &str,
    request: &SpeechRequest,
  ) -> Result<Vec<u8>>;
  async fn unload_model(&self, model: &str) -> Result<()>;
}
