use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::capability::pdf;
use crate::files::operations::{read_to_string, validate_file_exists};
use crate::mentions::{PathKind, classify_path, mime_type};
use crate::tool_manager::cache::ToolCache;
use crate::tool_manager::helpers::*;
use crate::tool_manager::tool::{Tool, ToolContext, ToolParams};
use crate::utils::hash;
use crate::utils::path::resolve_path;

pub const READ_FILE_TOOL_NAME: &str = "read_file";

#[derive(Clone)]
struct ReadEntry {
  hash: u64,
  start: usize,
  end: usize,
}

pub struct ReadFileTool {
  cache: ToolCache<String, ReadEntry>,
}

impl ReadFileTool {
  pub fn new() -> Self {
    return Self {
      cache: ToolCache::new(),
    };
  }

  fn read_empty(&self, path: &str, hash: u64, cwd: &Path) -> Result<String> {
    let key = cache_key(path, cwd);
    if let Some(entry) = self.cache.get(&key)
      && entry.hash == hash
    {
      return Ok("File unchanged since last read.".to_string());
    }
    self.cache.insert(
      key,
      ReadEntry {
        hash,
        start: 0,
        end: 0,
      },
    );
    return Ok("".to_string());
  }

  async fn read_text(
    &self,
    path: &str,
    params: &ToolParams,
    cwd: &Path,
  ) -> Result<String> {
    if params.contains_key("page") {
      bail!("Parameter 'page' only applies to PDF files");
    }

    let content = read_to_string(path)
      .await
      .context(format!("Cannot read file '{path}'"))?;

    let hash = hash::file_hash(&content);
    let lines: Vec<&str> = content.lines().collect();
    let total_lines = lines.len();

    let start_line: usize =
      get_optional_param::<usize>(params, READ_FILE_TOOL_NAME, "start_line")
        .unwrap_or(1)
        .saturating_sub(1);

    let end_line: Option<usize> =
      get_optional_param::<usize>(params, READ_FILE_TOOL_NAME, "end_line")
        .map(|v: usize| v.saturating_sub(1));

    if total_lines == 0 {
      return self.read_empty(path, hash, cwd);
    }

    let start = start_line.min(total_lines - 1);
    let end = end_line
      .map(|v| v.min(total_lines - 1))
      .unwrap_or(total_lines - 1);

    if start > end {
      bail!(
        "start_line ({}) is greater than end_line ({})",
        start + 1,
        end + 1
      );
    }

    let key = cache_key(path, cwd);
    if let Some(entry) = self.cache.get(&key)
      && entry.hash == hash
      && entry.start == start + 1
      && entry.end == end + 1
    {
      return Ok("File unchanged since last read.".to_string());
    }

    let selected_lines = &lines[start..=end];
    let append_loc: bool =
      get_optional_param::<bool>(params, READ_FILE_TOOL_NAME, "append_loc")
        .unwrap_or(false);

    let output: String = if append_loc {
      selected_lines
        .iter()
        .enumerate()
        .map(|(i, line)| format!("{}{} {}", start + i + 1, '\u{2192}', line))
        .collect::<Vec<String>>()
        .join("\n")
    } else {
      selected_lines.join("\n")
    };

    self.cache.insert(
      key,
      ReadEntry {
        hash,
        start: start + 1,
        end: end + 1,
      },
    );

    return Ok(output);
  }

  async fn read_pdf_page(
    &self,
    path: &str,
    params: &ToolParams,
  ) -> Result<String> {
    reject_line_params(params)?;
    let Some(page) =
      get_optional_param::<u32>(params, READ_FILE_TOOL_NAME, "page")
    else {
      bail!("PDF files require a 1-based 'page' parameter");
    };
    if page == 0 {
      bail!("Page numbers are 1-based");
    }

    let info = pdf::pdf_info(path)
      .await
      .context(format!("Failed to read PDF info for '{path}'"))?;
    if info.pages == 0 || page > info.pages {
      bail!(
        "Page {page} is out of range: '{path}' has {} page(s)",
        info.pages
      );
    }

    let image = pdf::render_page(path, page)
      .await
      .context(format!("Failed to render page {page} of '{path}'"))?;

    return Ok(format!("@{image} (Page {page} of {})", info.pages));
  }

  async fn read_image(
    &self,
    path: &str,
    params: &ToolParams,
  ) -> Result<String> {
    if params.contains_key("page") {
      bail!("Parameter 'page' only applies to PDF files");
    }
    reject_line_params(params)?;
    validate_file_exists(path).await?;
    if mime_type(path).is_none() {
      bail!("Unsupported image type for '{path}'");
    }
    return Ok(format!("@{path}"));
  }
}

fn reject_line_params(params: &ToolParams) -> Result<()> {
  for name in ["start_line", "end_line", "append_loc"] {
    if params.contains_key(name) {
      bail!("Parameter '{name}' only applies to text files");
    }
  }
  return Ok(());
}

#[async_trait::async_trait]
impl Tool for ReadFileTool {
  fn name(&self) -> &str {
    return READ_FILE_TOOL_NAME;
  }

  fn description(&self) -> &str {
    return "Read a file. Text files return their contents, optionally a 1-based line range; re-reading an unchanged file with the same path and range returns a short confirmation. PDF files render the requested 1-based page as an image. Image files attach the image to the conversation.";
  }

  fn parameters(&self) -> serde_json::Value {
    return serde_json::json!({
      "type": "object",
      "properties": {
        "path": {"type": "string", "description": "Path to the file"},
        "start_line": {"type": "integer", "description": "First line to read for text files, 1-based (default: 1)"},
        "end_line": {"type": "integer", "description": "Last line to read for text files, 1-based inclusive (default: end of file)"},
        "append_loc": {"type": "boolean", "description": "Prefix each text line with its line number"},
        "page": {"type": "integer", "description": "1-based page number for PDF files"},
      },
      "required": ["path"],
    });
  }

  fn is_read_only(&self) -> bool {
    return true;
  }

  fn reset_cache(&self) {
    self.cache.clear();
  }

  async fn execute(
    &self,
    params: ToolParams,
    context: &mut ToolContext<'_>,
  ) -> Result<String> {
    let path = get_param::<String>(&params, READ_FILE_TOOL_NAME, "path")?
      .trim_start_matches('@')
      .to_string();

    return match classify_path(&path) {
      Some(PathKind::Pdf) => self.read_pdf_page(&path, &params).await,
      Some(PathKind::Image) => self.read_image(&path, &params).await,
      _ => self.read_text(&path, &params, Path::new(context.cwd)).await,
    };
  }
}

fn cache_key(path: &str, cwd: &Path) -> String {
  return resolve_path(path, cwd).to_string_lossy().to_string();
}
