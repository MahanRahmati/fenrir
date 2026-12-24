use std::path::Path;

use anyhow::{Context, Result, bail};
use similar::{ChangeTag, TextDiff};

use crate::files::operations::{
  create_directory_all, file_exists, read_to_string, remove_file,
  validate_file_exists, write_file,
};
use crate::tool_manager::helpers::*;
use crate::tool_manager::preview::{
  ToolPreview, ToolPreviewLine, ToolPreviewLineKind,
};
use crate::tool_manager::tool::{Tool, ToolContext, ToolParams};

const PREVIEW_CONTEXT_RADIUS: usize = 3;

pub const PATCH_FILE_TOOL_NAME: &str = "patch_file";

const UPDATE_HEADER: &str = "*** Update File";
const WRITE_HEADER: &str = "*** Write File";
const DELETE_HEADER: &str = "*** Delete File";

pub struct PatchFileTool;

#[derive(Debug, Clone, PartialEq, Eq)]
enum HunkLine {
  Context(String),
  Removed(String),
  Added(String),
}

#[derive(Debug)]
enum Operation {
  Update {
    anchor: Option<String>,
    hunk: Vec<HunkLine>,
  },
  Write {
    content: String,
  },
  Delete,
}

#[derive(Debug)]
struct Patch {
  operation: Operation,
}

enum PlanOperation {
  Update {
    old_content: String,
    new_content: String,
  },
  Write {
    old_content: Option<String>,
    content: String,
  },
  Delete {
    old_content: Option<String>,
  },
}

struct PatchPlan {
  path: String,
  operation: PlanOperation,
}

impl Patch {
  fn parse(patch: &str) -> Result<Self> {
    let mut lines = patch.lines();
    let Some(header) = lines.next() else {
      bail!("Patch is empty");
    };
    let operation = match header {
      UPDATE_HEADER => Self::parse_update(&mut lines)?,
      WRITE_HEADER => Self::parse_write(&mut lines)?,
      DELETE_HEADER => Self::parse_delete(&mut lines)?,
      _ => {
        bail!(
          "Patch must start with '{UPDATE_HEADER}', '{WRITE_HEADER}', or '{DELETE_HEADER}'"
        );
      }
    };
    return Ok(Self { operation });
  }

  fn parse_update<'a>(
    lines: &mut impl Iterator<Item = &'a str>,
  ) -> Result<Operation> {
    let Some(first) = lines.next() else {
      bail!("Update File requires one hunk starting with '@@'");
    };
    let Some(anchor_text) = first.strip_prefix("@@") else {
      bail!("Update File requires one hunk starting with '@@', got '{first}'");
    };
    let anchor_text = anchor_text.trim();
    let anchor = if anchor_text.is_empty() {
      None
    } else {
      Some(anchor_text.to_string())
    };

    let mut hunk = Vec::new();
    for line in lines {
      if line.starts_with("@@") {
        bail!("Only one hunk is allowed per update");
      }
      let Some(prefix) = line.chars().next() else {
        bail!(
          "Invalid hunk line: an empty line. Prefix context lines with a space"
        );
      };
      let text = &line[prefix.len_utf8()..];
      let hunk_line = match prefix {
        ' ' => HunkLine::Context(text.to_string()),
        '-' => HunkLine::Removed(text.to_string()),
        '+' => HunkLine::Added(text.to_string()),
        _ => {
          bail!(
            "Invalid hunk line '{line}'. Lines must start with a space, '-', or '+'"
          );
        }
      };
      hunk.push(hunk_line);
    }

    let has_change = hunk
      .iter()
      .any(|line| matches!(line, HunkLine::Added(_) | HunkLine::Removed(_)));
    if !has_change {
      bail!("Update hunk must contain at least one added or removed line");
    }
    let has_match = hunk
      .iter()
      .any(|line| matches!(line, HunkLine::Context(_) | HunkLine::Removed(_)));
    if !has_match {
      bail!(
        "Update hunk must contain at least one context or removed line to match"
      );
    }
    return Ok(Operation::Update { anchor, hunk });
  }

  fn parse_write<'a>(
    lines: &mut impl Iterator<Item = &'a str>,
  ) -> Result<Operation> {
    let mut content_lines = Vec::new();
    for line in lines {
      let Some(text) = line.strip_prefix('+') else {
        bail!("Write File lines must start with '+', got '{line}'");
      };
      content_lines.push(text);
    }
    let mut content = content_lines.join("\n");
    if !content_lines.is_empty() {
      content.push('\n');
    }
    return Ok(Operation::Write { content });
  }

  fn parse_delete<'a>(
    lines: &mut impl Iterator<Item = &'a str>,
  ) -> Result<Operation> {
    if let Some(line) = lines.next() {
      bail!("Delete File takes no body, got '{line}'");
    }
    return Ok(Operation::Delete);
  }
}

impl PatchPlan {
  async fn load(params: &ToolParams) -> Result<Self> {
    let path = get_param::<String>(params, PATCH_FILE_TOOL_NAME, "path")?;
    if path.trim().is_empty() {
      bail!("Path must not be empty");
    }
    let patch_text =
      get_param::<String>(params, PATCH_FILE_TOOL_NAME, "patch")?;
    let patch = Patch::parse(&patch_text)?;

    let operation = match patch.operation {
      Operation::Update { anchor, hunk } => {
        let old_content = read_to_string(&path)
          .await
          .context(format!("Cannot read file '{path}'"))?;
        let new_content = apply_update(&old_content, anchor.as_deref(), &hunk)
          .with_context(|| format!("Cannot update '{path}'"))?;
        PlanOperation::Update {
          old_content,
          new_content,
        }
      }
      Operation::Write { content } => {
        let old_content = if file_exists(&path).await {
          read_to_string(&path).await.ok()
        } else {
          None
        };
        PlanOperation::Write {
          old_content,
          content,
        }
      }
      Operation::Delete => {
        validate_file_exists(&path).await?;
        let old_content = read_to_string(&path).await.ok();
        PlanOperation::Delete { old_content }
      }
    };
    return Ok(Self { path, operation });
  }

  fn preview(&self) -> ToolPreview {
    return match &self.operation {
      PlanOperation::Update {
        old_content,
        new_content,
      } => diff_preview(old_content, new_content),
      PlanOperation::Write {
        old_content: Some(old_content),
        content,
      } => diff_preview(old_content, content),
      PlanOperation::Write {
        old_content: None,
        content,
      } => added_preview(content),
      PlanOperation::Delete {
        old_content: Some(old_content),
      } => deleted_preview(old_content),
      PlanOperation::Delete { old_content: None } => ToolPreview::with_summary(
        vec![ToolPreviewLine::warning(
          "Binary or unreadable file will be deleted",
        )],
        "delete",
      ),
    };
  }

  async fn execute(&self) -> Result<String> {
    return match &self.operation {
      PlanOperation::Update { new_content, .. } => {
        write_file(&self.path, new_content).await?;
        Ok(format!("Successfully updated '{}'", self.path))
      }
      PlanOperation::Write { content, .. } => {
        create_parent_dirs(&self.path).await?;
        write_file(&self.path, content).await?;
        Ok(format!(
          "Successfully wrote {} bytes to '{}'",
          content.len(),
          self.path
        ))
      }
      PlanOperation::Delete { .. } => {
        remove_file(&self.path).await?;
        Ok(format!("Successfully removed '{}'", self.path))
      }
    };
  }
}

fn apply_update(
  content: &str,
  anchor: Option<&str>,
  hunk: &[HunkLine],
) -> Result<String> {
  let lines: Vec<&str> = content.lines().collect();
  let trailing_newline = content.ends_with('\n');
  let mut old_block: Vec<&str> = Vec::new();
  let mut new_block: Vec<&str> = Vec::new();
  for line in hunk {
    match line {
      HunkLine::Context(text) => {
        old_block.push(text);
        new_block.push(text);
      }
      HunkLine::Removed(text) => old_block.push(text),
      HunkLine::Added(text) => new_block.push(text),
    }
  }

  let start = match anchor {
    Some(anchor) => match lines.iter().position(|line| line.contains(anchor)) {
      Some(index) => index,
      None => {
        bail!(
          "Anchor '{anchor}' was not found. Expected block:\n{}",
          format_block(&old_block)
        );
      }
    },
    None => 0,
  };

  let matches = find_block(&lines[start..], &old_block);
  if matches.is_empty() {
    bail!(
      "Patch context was not found. Expected block:\n{}",
      format_block(&old_block)
    );
  }
  if matches.len() > 1 {
    bail!(
      "Patch context matches {} locations. Add more context lines to make the match unique. Expected block:\n{}",
      matches.len(),
      format_block(&old_block)
    );
  }

  let index = start + matches[0];
  let mut new_lines: Vec<&str> =
    Vec::with_capacity(lines.len() - old_block.len() + new_block.len());
  new_lines.extend_from_slice(&lines[..index]);
  new_lines.extend_from_slice(&new_block);
  new_lines.extend_from_slice(&lines[index + old_block.len()..]);

  let mut result = new_lines.join("\n");
  if trailing_newline && !new_lines.is_empty() {
    result.push('\n');
  }
  return Ok(result);
}

fn find_block(lines: &[&str], block: &[&str]) -> Vec<usize> {
  if block.is_empty() || block.len() > lines.len() {
    return Vec::new();
  }
  return lines
    .windows(block.len())
    .enumerate()
    .filter(|(_, window)| *window == block)
    .map(|(index, _)| index)
    .collect();
}

fn format_block(block: &[&str]) -> String {
  return block
    .iter()
    .map(|line| format!("| {line}"))
    .collect::<Vec<_>>()
    .join("\n");
}

fn diff_preview(old_content: &str, new_content: &str) -> ToolPreview {
  if old_content == new_content {
    return ToolPreview::with_summary(
      vec![ToolPreviewLine::warning("No changes")],
      "no changes",
    );
  }

  let diff = TextDiff::from_lines(old_content, new_content);
  let mut lines = Vec::new();
  let mut added = 0;
  let mut removed = 0;

  for (hunk_index, hunk) in diff
    .unified_diff()
    .context_radius(PREVIEW_CONTEXT_RADIUS)
    .iter_hunks()
    .enumerate()
  {
    if hunk_index > 0 {
      lines.push(ToolPreviewLine::hunk());
    }

    for change in hunk.iter_changes() {
      match change.tag() {
        ChangeTag::Insert => added += 1,
        ChangeTag::Delete => removed += 1,
        ChangeTag::Equal => {}
      }

      let (kind, index) = match change.tag() {
        ChangeTag::Equal => (ToolPreviewLineKind::Context, change.new_index()),
        ChangeTag::Delete => (ToolPreviewLineKind::Removed, change.old_index()),
        ChangeTag::Insert => (ToolPreviewLineKind::Added, change.new_index()),
      };
      let number = index.unwrap_or_default() + 1;
      let text = change.value().trim_end_matches(['\n', '\r']);
      lines.push(ToolPreviewLine::numbered(kind, number, text));
    }
  }

  return ToolPreview::with_summary(lines, format_stat(added, removed));
}

fn deleted_preview(content: &str) -> ToolPreview {
  if content.is_empty() {
    return ToolPreview::with_summary(
      vec![ToolPreviewLine::plain("(empty file)")],
      "delete",
    );
  }
  let lines: Vec<ToolPreviewLine> = content
    .lines()
    .enumerate()
    .map(|(index, line)| {
      ToolPreviewLine::numbered(ToolPreviewLineKind::Removed, index + 1, line)
    })
    .collect();
  let count = lines.len();
  return ToolPreview::with_summary(lines, format!("-{count}"));
}

fn added_preview(content: &str) -> ToolPreview {
  if content.is_empty() {
    return ToolPreview::with_summary(
      vec![ToolPreviewLine::plain("(empty file)")],
      "empty file",
    );
  }
  let lines: Vec<ToolPreviewLine> = content
    .lines()
    .enumerate()
    .map(|(index, line)| {
      ToolPreviewLine::numbered(ToolPreviewLineKind::Added, index + 1, line)
    })
    .collect();
  let count = lines.len();
  return ToolPreview::with_summary(lines, format!("+{count}"));
}

fn format_stat(added: usize, removed: usize) -> String {
  return match (added, removed) {
    (0, 0) => "no changes".to_string(),
    (added, 0) => format!("+{added}"),
    (0, removed) => format!("-{removed}"),
    (added, removed) => format!("+{added} -{removed}"),
  };
}

async fn create_parent_dirs(path: &str) -> Result<()> {
  let Some(parent) = Path::new(path).parent() else {
    return Ok(());
  };
  if parent.as_os_str().is_empty() {
    return Ok(());
  }
  let Some(parent) = parent.to_str() else {
    return Ok(());
  };
  return create_directory_all(parent).await;
}

#[async_trait::async_trait]
impl Tool for PatchFileTool {
  fn name(&self) -> &str {
    return PATCH_FILE_TOOL_NAME;
  }

  fn description(&self) -> &str {
    return "Edit one file with a patch. Read the file first, copy context lines exactly, and include enough lines for a unique match. Use '*** Update File' with exactly one '@@' hunk of space-prefixed context, '-' removed, and '+' added lines. Use '*** Write File' with '+' lines to create or replace a file, creating parent directories. Use '*** Delete File' to remove a file.";
  }

  fn parameters(&self) -> serde_json::Value {
    return serde_json::json!({
      "type": "object",
      "properties": {
        "path": {"type": "string", "description": "Path of the file to patch"},
        "patch": {"type": "string", "description": "Patch body starting with '*** Update File', '*** Write File', or '*** Delete File'"},
      },
      "required": ["path", "patch"],
    });
  }

  fn is_read_only(&self) -> bool {
    return false;
  }

  async fn preview(&self, params: &ToolParams) -> Option<ToolPreview> {
    let plan = PatchPlan::load(params).await.ok()?;
    return Some(plan.preview());
  }

  async fn execute(
    &self,
    params: ToolParams,
    _context: &mut ToolContext<'_>,
  ) -> Result<String> {
    let plan = PatchPlan::load(&params).await?;
    return plan.execute().await;
  }
}
