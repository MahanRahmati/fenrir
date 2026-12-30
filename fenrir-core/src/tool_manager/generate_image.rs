use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use tokio::sync::mpsc;

use crate::engine::protocol::{ServerEvent, SessionEvent};
use crate::files::operations::{create_directory_all, read_bytes, write_bytes};
use crate::provider_manager::{
  ImageFormat, ImageInput, ImageProgress, ImageProgressReporter, ImageRequest,
};
use crate::tool_manager::helpers::{get_optional_param, get_param};
use crate::tool_manager::tool::{Tool, ToolContext, ToolParams};
use crate::utils::path::{
  data_dir, is_directory_destination, resolve_path, timestamped_name,
};
use crate::vlog;

pub const GENERATE_IMAGE_TOOL_NAME: &str = "generate_image";

pub struct GenerateImageTool;

#[async_trait::async_trait]
impl Tool for GenerateImageTool {
  fn name(&self) -> &str {
    return GENERATE_IMAGE_TOOL_NAME;
  }

  fn description(&self) -> &str {
    return "Generate an image or edit an existing one and save it to a file.";
  }

  fn parameters(&self) -> serde_json::Value {
    return serde_json::json!({
      "type": "object",
      "properties": {
        "prompt": {
          "type": "string",
          "description": "Text description of the image to generate"
        },
        "width": {
          "type": "integer",
          "description": "Image width in pixels"
        },
        "height": {
          "type": "integer",
          "description": "Image height in pixels"
        },
        "reference_images": {
          "type": "array",
          "items": {
            "type": "string"
          },
          "description": "Paths to existing PNG, JPEG, or WebP images to use as visual references"
        },
        "path": {
          "type": "string",
          "description": "File path for the saved image."
        }
      },
      "required": ["prompt"],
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
    let prompt =
      get_param::<String>(&params, GENERATE_IMAGE_TOOL_NAME, "prompt")?;
    if prompt.trim().is_empty() {
      bail!("Parameter 'prompt' for generate_image must not be empty");
    }
    let width =
      get_optional_param::<u32>(&params, GENERATE_IMAGE_TOOL_NAME, "width");
    if width == Some(0) {
      bail!("Parameter 'width' for generate_image must be greater than 0");
    }
    let height =
      get_optional_param::<u32>(&params, GENERATE_IMAGE_TOOL_NAME, "height");
    if height == Some(0) {
      bail!("Parameter 'height' for generate_image must be greater than 0");
    }
    let requested =
      get_optional_param::<String>(&params, GENERATE_IMAGE_TOOL_NAME, "path")
        .filter(|path| !path.trim().is_empty());
    let destination = resolve_destination(requested, context.cwd)?;
    let reference_paths = parse_reference_paths(&params)?;
    let reference_images =
      load_reference_images(reference_paths, context.cwd).await?;

    let Some(model) = context
      .image_model
      .cloned()
      .or_else(|| context.provider_manager.default_image_model())
    else {
      bail!("No image model is configured.");
    };
    if context
      .config
      .general
      .unload_chat_model_for_image_generation
      && let Err(error) =
        context.provider_manager.unload_model(context.model).await
    {
      vlog!("Failed to unload chat model before image generation: {error}");
    }
    let request = ImageRequest {
      prompt,
      width,
      height,
      batch_count: Some(1),
      output_format: Some(ImageFormat::Png),
      reference_images,
    };
    let (progress_reporter, forwarder) = if context.emit_tool_events {
      let (sender, mut receiver) = mpsc::unbounded_channel::<ImageProgress>();
      let events = context.events.clone();
      let correlation = context.correlation;
      let tool_call_id = context.tool_call_id.to_string();
      let subagent = context.subagent.clone();
      let forwarder = tokio::spawn(async move {
        while let Some(progress) = receiver.recv().await {
          let _ = events
            .send(SessionEvent::Event(ServerEvent::ToolProgress {
              correlation,
              id: tool_call_id.clone(),
              message: progress.label(),
              subagent: subagent.clone(),
            }))
            .await;
        }
      });
      let reporter = ImageProgressReporter::new(sender);
      reporter.report(ImageProgress::generating());
      (Some(reporter), Some(forwarder))
    } else {
      (None, None)
    };
    let generated = context
      .provider_manager
      .generate_image(&model, &request, progress_reporter.as_ref())
      .await;
    drop(progress_reporter);
    if let Some(forwarder) = forwarder {
      let _ = forwarder.await;
    }
    let images = generated
      .map_err(|error| anyhow!("Failed to generate image: {error:#}"))?;
    let Some(image) = images.into_iter().next() else {
      bail!("Image generation returned no images");
    };
    save_image(&destination, &image.bytes).await?;
    let path = destination.to_string_lossy();
    return Ok(format!("Image saved to {path}"));
  }
}

fn parse_reference_paths(params: &ToolParams) -> Result<Vec<String>> {
  let Some(raw) = params.get("reference_images") else {
    return Ok(Vec::new());
  };
  let paths: Vec<String> = serde_json::from_str(raw).context(
    "Parameter 'reference_images' for generate_image must be an array of image paths",
  )?;
  if paths.iter().any(|path| path.trim().is_empty()) {
    bail!(
      "Parameter 'reference_images' for generate_image must not contain empty paths"
    );
  }
  return Ok(paths);
}

async fn load_reference_images(
  paths: Vec<String>,
  cwd: &str,
) -> Result<Vec<ImageInput>> {
  let mut images = Vec::with_capacity(paths.len());
  for path in paths {
    let resolved = resolve_path(&path, Path::new(cwd));
    let Some(media_type) = image_media_type(&resolved) else {
      bail!("Reference image '{path}' must be a PNG, JPEG, or WebP file");
    };
    let bytes = read_bytes(&resolved.to_string_lossy())
      .await
      .context(format!("Cannot read reference image '{path}'"))?;
    if bytes.is_empty() {
      bail!("Reference image '{path}' is empty");
    }
    let Some(file_name) = resolved.file_name() else {
      bail!("Reference image '{path}' has no file name");
    };
    images.push(ImageInput {
      bytes,
      media_type: media_type.to_string(),
      file_name: file_name.to_string_lossy().to_string(),
    });
  }
  return Ok(images);
}

fn image_media_type(path: &Path) -> Option<&'static str> {
  let extension = path.extension()?.to_str()?.to_ascii_lowercase();
  return match extension.as_str() {
    "png" => Some("image/png"),
    "jpg" | "jpeg" => Some("image/jpeg"),
    "webp" => Some("image/webp"),
    _ => None,
  };
}

fn resolve_destination(
  requested: Option<String>,
  cwd: &str,
) -> Result<PathBuf> {
  let filename = timestamped_name("image", ".png");
  let Some(requested) = requested else {
    return Ok(data_dir("images")?.join(filename));
  };
  let resolved = resolve_path(&requested, Path::new(cwd));
  if is_directory_destination(&resolved, &requested) {
    return Ok(resolved.join(filename));
  }
  return Ok(resolved.with_extension("png"));
}

async fn save_image(path: &Path, bytes: &[u8]) -> Result<()> {
  if let Some(parent) = path.parent() {
    let parent = parent.to_string_lossy();
    create_directory_all(&parent)
      .await
      .context(format!("Cannot create directory '{parent}'"))?;
  }
  return write_bytes(&path.to_string_lossy(), bytes)
    .await
    .context(format!("Cannot save image to '{}'", path.display()));
}
