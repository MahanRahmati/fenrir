use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use reqwest::multipart::{Form, Part};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::capability::pdf;
use crate::files::operations::{read_bytes, read_to_string};
use crate::mentions::{
  PathKind, classify_path, extract_paths, mime_type, skill_context,
  split_skill_mentions, strip_attached_mentions,
};
use crate::network::HttpClient;
use crate::network::sse::SSEChunk;
use crate::prompt::think::strip_inline_reasoning;
use crate::provider_manager::provider::{
  ChatResponse, ChatStreamDelta, ChatUsage, GeneratedImage, ImageFormat,
  ImageRequest, SpeechRequest, StreamToolCallDelta, ToolCall,
};
use crate::session_manager::Message;
use crate::skill_manager::SkillRegistry;
use crate::tool_manager::tool::ToolSpec;
use crate::utils::path::resolve_path;
use crate::vlog;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

#[derive(Debug, Serialize, Deserialize)]
pub struct ChatCompletionRequest {
  pub model: String,
  pub messages: Vec<ChatMessage>,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub tools: Vec<ChatTool>,
  pub stream: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub stream_options: Option<StreamOptions>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub extra_body: Option<ExtraBody>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ExtraBody {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub metadata: Option<ExtraMetadata>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ExtraMetadata {
  pub source: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StreamOptions {
  pub include_usage: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChatMessage {
  pub role: String,
  pub content: Option<ChatContent>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub tool_calls: Option<Vec<ChatToolCall>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub tool_call_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ChatContent {
  Text(String),
  Parts(Vec<ContentPart>),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentPart {
  Text { text: String },
  ImageUrl { image_url: ImageUrlPart },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImageUrlPart {
  pub url: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChatToolCall {
  pub id: String,
  #[serde(rename = "type")]
  pub call_type: String,
  pub function: ChatToolFunction,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChatToolFunction {
  pub name: String,
  pub arguments: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChatTool {
  #[serde(rename = "type")]
  pub tool_type: String,
  pub function: ToolFunction,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ToolFunction {
  pub name: String,
  pub description: String,
  pub parameters: Value,
}

#[derive(Debug, Deserialize)]
pub struct ChatCompletionResponse {
  pub choices: Vec<ResponseChoice>,
  pub usage: Option<ChatUsage>,
}

#[derive(Debug, Deserialize)]
pub struct ResponseChoice {
  pub message: ResponseMessage,
}

#[derive(Debug, Deserialize)]
pub struct ResponseMessage {
  pub content: Option<String>,
  #[serde(alias = "reasoning")]
  pub reasoning_content: Option<String>,
  #[serde(default)]
  pub tool_calls: Vec<ApiResponseToolCall>,
}

#[derive(Debug, Deserialize)]
pub struct ApiResponseToolCall {
  pub id: String,
  pub function: ApiFunctionCall,
}

#[derive(Debug, Deserialize)]
pub struct ApiFunctionCall {
  pub name: String,
  pub arguments: String,
}

#[derive(Debug, Deserialize)]
pub struct ChatCompletionStreamResponse {
  pub choices: Vec<StreamChoice>,
  pub usage: Option<ChatUsage>,
}

#[derive(Debug, Deserialize)]
pub struct StreamChoice {
  pub delta: StreamDelta,
}

#[derive(Debug, Default, Deserialize)]
pub struct StreamDelta {
  pub content: Option<String>,
  #[serde(alias = "reasoning")]
  pub reasoning_content: Option<String>,
  #[serde(default)]
  pub tool_calls: Vec<StreamToolCall>,
}

#[derive(Debug, Deserialize)]
pub struct StreamToolCall {
  pub index: usize,
  pub id: Option<String>,
  pub function: Option<StreamFunction>,
}

#[derive(Debug, Deserialize)]
pub struct StreamFunction {
  pub name: Option<String>,
  pub arguments: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ModelsResponse {
  pub data: Vec<ModelEntry>,
}

#[derive(Debug, Deserialize)]
pub struct ModelEntry {
  pub id: String,
  #[serde(default)]
  pub meta: Option<ModelMeta>,
  #[serde(default)]
  pub context_length: Option<u64>,
  #[serde(default)]
  pub limit: Option<ModelLimit>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ModelMeta {
  pub n_ctx: Option<u64>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ModelLimit {
  pub context: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct UnloadModelRequest {
  pub model: String,
}

#[derive(Debug, Serialize)]
pub struct ImageGenerationRequest {
  pub model: String,
  pub prompt: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub n: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub size: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub output_format: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SpeechGenerationRequest {
  pub model: String,
  pub input: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub voice: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub lang: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub speed: Option<f32>,
  pub response_format: String,
}

pub fn build_speech_request(
  model: &str,
  request: &SpeechRequest,
) -> SpeechGenerationRequest {
  return SpeechGenerationRequest {
    model: model.to_string(),
    input: request.input.clone(),
    voice: request.voice.clone(),
    lang: request.lang.clone(),
    speed: request.speed,
    response_format: "wav".to_string(),
  };
}

#[derive(Debug, Deserialize)]
pub struct ImageGenerationResponse {
  #[serde(default)]
  pub data: Vec<ImageData>,
  #[serde(default)]
  pub output_format: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ImageData {
  #[serde(default)]
  pub b64_json: Option<String>,
  #[serde(default)]
  pub url: Option<String>,
}

pub fn build_image_request(
  model: &str,
  request: &ImageRequest,
) -> ImageGenerationRequest {
  let size = match (request.width, request.height) {
    (Some(width), Some(height)) => Some(format!("{width}x{height}")),
    _ => None,
  };
  return ImageGenerationRequest {
    model: model.to_string(),
    prompt: request.prompt.clone(),
    n: request.batch_count,
    size,
    output_format: request.output_format.map(|f| f.as_str().to_string()),
  };
}

pub fn build_image_edit_form(
  model: &str,
  request: &ImageRequest,
) -> Result<Form> {
  let mut form = Form::new()
    .text("model", model.to_string())
    .text("prompt", request.prompt.clone());
  if let Some(n) = request.batch_count {
    form = form.text("n", n.to_string());
  }
  if let (Some(width), Some(height)) = (request.width, request.height) {
    form = form.text("size", format!("{width}x{height}"));
  }
  if let Some(format) = request.output_format {
    form = form.text("output_format", format.as_str().to_string());
  }
  for image in &request.reference_images {
    let part = Part::bytes(image.bytes.clone())
      .file_name(image.file_name.clone())
      .mime_str(&image.media_type)
      .context(format!(
        "Invalid reference image media type '{}'",
        image.media_type
      ))?;
    form = form.part("image[]", part);
  }
  return Ok(form);
}

pub async fn parse_image_response(
  response: ImageGenerationResponse,
  client: &HttpClient,
  requested_format: Option<ImageFormat>,
) -> Result<Vec<GeneratedImage>> {
  if response.data.is_empty() {
    bail!("Image generation returned no images");
  }
  let format = match &response.output_format {
    Some(name) => ImageFormat::from_name(name)?,
    None => requested_format.unwrap_or(ImageFormat::Png),
  };
  let mut images = Vec::with_capacity(response.data.len());
  for item in response.data {
    let bytes = if let Some(encoded) = item.b64_json {
      STANDARD
        .decode(encoded.trim())
        .context("Failed to decode base64 image data")?
    } else if let Some(url) = item.url {
      client.get_bytes(&url).await.with_context(|| {
        format!("Failed to download generated image from '{url}'")
      })?
    } else {
      bail!("Image response contains neither b64_json nor url");
    };
    images.push(GeneratedImage { bytes, format });
  }
  return Ok(images);
}

pub fn build_headers(api_key: Option<&str>) -> HashMap<String, String> {
  let mut headers = HashMap::new();
  headers.insert("Content-Type".to_string(), "application/json".to_string());
  if let Some(api_key) = api_key {
    headers.insert("Authorization".to_string(), format!("Bearer {api_key}"));
  }
  return headers;
}

pub fn build_chat_tools(tools: &[ToolSpec]) -> Vec<ChatTool> {
  tools
    .iter()
    .map(|t| ChatTool {
      tool_type: "function".to_string(),
      function: ToolFunction {
        name: t.name.clone(),
        description: t.description.clone(),
        parameters: t.parameters.clone(),
      },
    })
    .collect()
}

pub async fn build_messages(
  messages: &[Message],
  skills: Option<&SkillRegistry>,
  cwd: &str,
) -> Result<Vec<ChatMessage>> {
  let mut chat_messages: Vec<ChatMessage> = Vec::new();
  for msg in messages {
    if msg.role == "reasoning" {
      continue;
    }

    let content = if msg.content.is_empty() {
      None
    } else if msg.role == "assistant" {
      let content = strip_inline_reasoning(&msg.content);
      if content.is_empty() {
        None
      } else {
        Some(ChatContent::Text(content))
      }
    } else if msg.role != "user" && msg.role != "tool" {
      Some(ChatContent::Text(msg.content.clone()))
    } else {
      let skills = if msg.role == "user" { skills } else { None };
      Some(
        build_content_parts(&msg.content, msg.role == "user", skills, cwd)
          .await?,
      )
    };

    let tool_calls = msg.tool_calls.as_ref().map(|calls| {
      calls
        .iter()
        .map(|tc| ChatToolCall {
          id: tc.id.clone(),
          call_type: tc.call_type.clone(),
          function: ChatToolFunction {
            name: tc.function.name.clone(),
            arguments: tc.function.arguments.clone(),
          },
        })
        .collect()
    });

    chat_messages.push(ChatMessage {
      role: msg.role.clone(),
      content,
      tool_calls,
      tool_call_id: msg.tool_call_id.clone(),
    });
  }
  return Ok(chat_messages);
}

pub async fn build_request(
  model: &str,
  messages: &[Message],
  tools: &[ToolSpec],
  stream: bool,
  extra_body: Option<ExtraBody>,
  skills: Option<&SkillRegistry>,
  cwd: &str,
) -> Result<ChatCompletionRequest> {
  let chat_messages = build_messages(messages, skills, cwd).await?;
  let chat_tools = build_chat_tools(tools);
  return Ok(ChatCompletionRequest {
    model: model.to_string(),
    messages: chat_messages,
    tools: chat_tools,
    stream,
    stream_options: if stream {
      Some(StreamOptions {
        include_usage: true,
      })
    } else {
      None
    },
    extra_body,
  });
}

pub fn parse_response(
  response: &ChatCompletionResponse,
) -> Result<ChatResponse> {
  if response.choices.is_empty() {
    bail!("Empty response choices");
  }
  let choice = &response.choices[0];
  let content = choice.message.content.clone();
  let reasoning = choice.message.reasoning_content.clone();
  let tool_calls: Vec<ToolCall> = choice
    .message
    .tool_calls
    .iter()
    .map(|tc| ToolCall {
      id: tc.id.clone(),
      name: tc.function.name.clone(),
      arguments: tc.function.arguments.clone(),
    })
    .collect();

  for tc in &tool_calls {
    vlog!(
      "LLM tool call: {} with arguments: {}",
      tc.name,
      tc.arguments
    );
  }
  vlog!(
    "Chat response: content={}, tool_calls={}",
    content.as_deref().unwrap_or("none"),
    tool_calls.len()
  );

  return Ok(ChatResponse {
    content,
    reasoning,
    tool_calls,
    usage: response.usage,
  });
}

pub fn parse_sse_chunk(chunk: SSEChunk) -> Option<Result<ChatStreamDelta>> {
  if chunk.event == "error" {
    return Some(Err(anyhow!("Failed to parse sse '{}'", chunk.data)));
  }
  let data = chunk.data.trim();
  if data.is_empty() || data == "[DONE]" {
    return None;
  }
  match serde_json::from_str::<ChatCompletionStreamResponse>(data) {
    Ok(stream_resp) => {
      let usage = stream_resp.usage;
      let Some(choice) = stream_resp.choices.into_iter().next() else {
        if let Some(usage) = usage {
          return Some(Ok(ChatStreamDelta {
            content: None,
            reasoning: None,
            tool_calls: Vec::new(),
            usage: Some(usage),
          }));
        }
        return None;
      };
      let delta = choice.delta;
      let tool_calls = delta
        .tool_calls
        .into_iter()
        .map(|tc| StreamToolCallDelta {
          index: tc.index,
          id: tc.id,
          name: tc.function.as_ref().and_then(|f| f.name.clone()),
          arguments: tc.function.map(|f| f.arguments.unwrap_or_default()),
        })
        .collect();
      let content = delta.content.filter(|text| !text.is_empty());
      let reasoning = delta.reasoning_content.filter(|text| !text.is_empty());
      return Some(Ok(ChatStreamDelta {
        content,
        reasoning,
        tool_calls,
        usage,
      }));
    }
    Err(e) => {
      return Some(Err(e).context("Failed to parse stream chunk"));
    }
  }
}

async fn build_content_parts(
  content: &str,
  strict: bool,
  skills: Option<&SkillRegistry>,
  cwd: &str,
) -> Result<ChatContent> {
  let cwd = Path::new(cwd);
  let mut text = content.to_string();
  let mut mentioned = Vec::new();
  if let Some(skills) = skills {
    let (remaining, found) = split_skill_mentions(&text, skills);
    text = remaining;
    mentioned = found;
  }
  let paths = extract_paths(&text);
  if paths.is_empty() && mentioned.is_empty() {
    return Ok(ChatContent::Text(content.to_string()));
  }
  let mut parts = Vec::new();
  let mut attached: Vec<String> = Vec::new();
  for path in paths {
    let kind = match classify_path(&path) {
      Some(kind) => kind,
      None => {
        if strict {
          bail!("Cannot attach '{path}': unsupported file (no extension)");
        }
        continue;
      }
    };
    let resolved = resolve_path(&path, cwd).to_string_lossy().to_string();
    match kind {
      PathKind::Image => {
        let bytes = match read_bytes(&resolved).await {
          Ok(bytes) => bytes,
          Err(e) => {
            if strict {
              return Err(e).context(format!("Cannot attach '@{path}'"));
            }
            continue;
          }
        };
        let Some(mime) = mime_type(&path) else {
          if strict {
            bail!("Cannot attach '@{path}': unsupported image type");
          }
          continue;
        };
        let encoded = STANDARD.encode(&bytes);
        parts.push(ContentPart::Text {
          text: format!("@{path} (attached as image below)"),
        });
        parts.push(ContentPart::ImageUrl {
          image_url: ImageUrlPart {
            url: format!("data:{mime};base64,{encoded}"),
          },
        });
        attached.push(path);
      }
      PathKind::Text => {
        let contents = match read_to_string(&resolved).await {
          Ok(contents) => contents,
          Err(e) => {
            if strict {
              return Err(e).context(format!("Cannot attach '@{path}'"));
            }
            continue;
          }
        };
        parts.push(ContentPart::Text {
          text: format!("@{path}:\n{contents}"),
        });
        attached.push(path);
      }
      PathKind::Pdf => {
        let info = match pdf::pdf_info(&resolved).await {
          Ok(info) => info,
          Err(e) => {
            if strict {
              return Err(e).context(format!("Cannot inspect '@{path}'"));
            }
            continue;
          }
        };
        parts.push(ContentPart::Text {
          text: format!(
            "@{path} ({} pages, {}). Pages are not attached — use the read_file tool with the path (without the @ symbol) and a 1-based page number to view any page as an image.",
            info.pages, info.file_size
          ),
        });
        attached.push(path);
      }
    }
  }
  if !attached.is_empty() {
    text = strip_attached_mentions(&text, &attached);
  }
  if let Some(prompt) = skill_context(&mentioned, &text) {
    parts.insert(0, ContentPart::Text { text: prompt });
  } else if !text.trim().is_empty() {
    parts.insert(0, ContentPart::Text { text });
  }
  return Ok(ChatContent::Parts(parts));
}

pub fn parse_context_window(
  response: &ModelsResponse,
  model: &str,
) -> Option<u64> {
  response
    .data
    .iter()
    .find(|entry| entry.id == model)
    .and_then(|entry| {
      entry
        .meta
        .clone()
        .and_then(|meta| meta.n_ctx)
        .or(entry.context_length)
        .or(entry.limit.as_ref().and_then(|limit| limit.context))
    })
    .filter(|n_ctx| *n_ctx > 0)
}
