use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};

use crate::files::operations::{create_directory_all, write_bytes};
use crate::provider_manager::SpeechRequest;
use crate::tool_manager::helpers::{get_optional_param, get_param};
use crate::tool_manager::tool::{Tool, ToolContext, ToolParams};
use crate::utils::path::{
  data_dir, is_directory_destination, resolve_path, timestamped_name,
};

pub const GENERATE_SPEECH_TOOL_NAME: &str = "generate_speech";

pub struct GenerateSpeechTool;

#[async_trait::async_trait]
impl Tool for GenerateSpeechTool {
  fn name(&self) -> &str {
    return GENERATE_SPEECH_TOOL_NAME;
  }

  fn description(&self) -> &str {
    return "Generate speech audio from text and save it to a file.";
  }

  fn parameters(&self) -> serde_json::Value {
    return serde_json::json!({
      "type": "object",
      "properties": {
        "text": {
          "type": "string",
          "description": "Text to convert to speech"
        },
        "voice": {
          "type": "string",
          "description": "Voice name to use for speech"
        },
        "lang": {
          "type": "string",
          "description": "Language code for speech"
        },
        "path": {
          "type": "string",
          "description": "File path for the saved audio."
        }
      },
      "required": ["text"],
    });
  }

  fn is_read_only(&self) -> bool {
    return false;
  }

  async fn execute(
    &self,
    params: ToolParams,
    context: &mut ToolContext<'_>,
  ) -> Result<String> {
    let text = get_param::<String>(&params, GENERATE_SPEECH_TOOL_NAME, "text")?;
    if text.trim().is_empty() {
      bail!("Parameter 'text' for generate_speech must not be empty");
    }
    let voice =
      get_optional_param::<String>(&params, GENERATE_SPEECH_TOOL_NAME, "voice")
        .filter(|voice| !voice.trim().is_empty());
    let lang =
      get_optional_param::<String>(&params, GENERATE_SPEECH_TOOL_NAME, "lang")
        .filter(|lang| !lang.trim().is_empty());
    let requested =
      get_optional_param::<String>(&params, GENERATE_SPEECH_TOOL_NAME, "path")
        .filter(|path| !path.trim().is_empty());
    let destination = resolve_destination(requested, context.cwd)?;
    let Some(model) = context
      .tts_model
      .cloned()
      .or_else(|| context.provider_manager.default_tts_model())
    else {
      bail!("No TTS model is configured.");
    };
    let request = SpeechRequest {
      input: text,
      voice,
      lang,
    };
    let bytes = context
      .provider_manager
      .generate_speech(&model, &request)
      .await
      .map_err(|error| anyhow!("Failed to generate speech: {error:#}"))?;
    if bytes.is_empty() {
      bail!("Speech generation returned no audio");
    }
    save_speech(&destination, &bytes).await?;
    let path = destination.to_string_lossy();
    return Ok(format!("Speech saved to {path}"));
  }
}

fn resolve_destination(
  requested: Option<String>,
  cwd: &str,
) -> Result<PathBuf> {
  let filename = timestamped_name("speech", ".wav");
  let Some(requested) = requested else {
    return Ok(data_dir("speech")?.join(filename));
  };
  let resolved = resolve_path(&requested, Path::new(cwd));
  if is_directory_destination(&resolved, &requested) {
    return Ok(resolved.join(filename));
  }
  return Ok(resolved.with_extension("wav"));
}

async fn save_speech(path: &Path, bytes: &[u8]) -> Result<()> {
  if let Some(parent) = path.parent() {
    let parent = parent.to_string_lossy();
    create_directory_all(&parent)
      .await
      .context(format!("Cannot create directory '{parent}'"))?;
  }
  return write_bytes(&path.to_string_lossy(), bytes)
    .await
    .context(format!("Cannot save speech to '{}'", path.display()));
}
