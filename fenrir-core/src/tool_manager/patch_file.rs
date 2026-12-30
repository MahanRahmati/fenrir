use std::fmt::Write;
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
const MAX_SNIPPET_CHARS: usize = 120;
const MAX_SHOWN_MATCHES: usize = 5;
const MAX_HINT_LINES: usize = 12;
const HINT_CONTEXT_BEFORE: usize = 3;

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

#[derive(Debug, Clone, PartialEq, Eq)]
struct Hunk {
  anchor: Option<String>,
  lines: Vec<HunkLine>,
}

#[derive(Clone)]
struct SourceLine {
  text: String,
  ending: String,
}

#[derive(Debug)]
enum Operation {
  Update { hunks: Vec<Hunk> },
  Write { lines: Vec<String> },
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
  fn parse(patch: &str, path: &str) -> Result<Self> {
    let mut lines = patch.lines();
    let Some(header) = lines.next() else {
      bail!("Patch is empty");
    };
    let (name, declared_path) = match header.split_once(':') {
      Some((name, value)) => (name.trim_end(), Some(value.trim())),
      None => (header, None),
    };
    if let Some(declared_path) = declared_path
      && !declared_path.is_empty()
      && declared_path != path
    {
      bail!("Patch header path '{declared_path}' does not match path '{path}'");
    }
    let operation = match name {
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
    let mut hunks = Vec::new();
    let mut current: Option<Hunk> = None;
    for line in lines {
      if let Some(anchor_text) = line.strip_prefix("@@") {
        if let Some(hunk) = current.take() {
          validate_hunk(&hunk.lines)?;
          hunks.push(hunk);
        }
        let anchor_text = anchor_text.trim();
        let anchor = if anchor_text.is_empty() {
          None
        } else {
          Some(anchor_text.to_string())
        };
        current = Some(Hunk {
          anchor,
          lines: Vec::new(),
        });
        continue;
      }
      let Some(hunk) = current.as_mut() else {
        bail!("Update File requires a hunk starting with '@@', got '{line}'");
      };
      let Some(prefix) = line.chars().next() else {
        bail!(
          "Invalid hunk line: empty line. Prefix context lines with a space"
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
      hunk.lines.push(hunk_line);
    }
    if let Some(hunk) = current {
      validate_hunk(&hunk.lines)?;
      hunks.push(hunk);
    }
    if hunks.is_empty() {
      bail!("Update File requires at least one hunk starting with '@@'");
    }
    return Ok(Operation::Update { hunks });
  }

  fn parse_write<'a>(
    lines: &mut impl Iterator<Item = &'a str>,
  ) -> Result<Operation> {
    let mut content_lines = Vec::new();
    for line in lines {
      let Some(text) = line.strip_prefix('+') else {
        bail!("Write File lines must start with '+', got '{line}'");
      };
      content_lines.push(text.to_string());
    }
    return Ok(Operation::Write {
      lines: content_lines,
    });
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
    let patch = Patch::parse(&patch_text, &path)?;

    let operation = match patch.operation {
      Operation::Update { hunks } => {
        let old_content = read_to_string(&path)
          .await
          .context(format!("Cannot read file '{path}'"))?;
        let new_content =
          apply_update(&old_content, &hunks).map_err(|error| {
            anyhow::anyhow!("Cannot update '{path}': {error}")
          })?;
        if new_content == old_content {
          bail!("No changes to apply: the patch leaves '{path}' unchanged");
        }
        PlanOperation::Update {
          old_content,
          new_content,
        }
      }
      Operation::Write { lines } => {
        let old_content = if file_exists(&path).await {
          read_to_string(&path).await.ok()
        } else {
          None
        };
        let content = build_write_content(&lines, old_content.as_deref());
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
          "This file is binary or unreadable, so the preview is unavailable.",
        )],
        "delete",
      ),
    };
  }

  async fn execute(&self) -> Result<String> {
    return match &self.operation {
      PlanOperation::Update { new_content, .. } => {
        write_file(&self.path, new_content).await?;
        Ok(format!("Updated '{}'", self.path))
      }
      PlanOperation::Write { content, .. } => {
        create_parent_dirs(&self.path).await?;
        write_file(&self.path, content).await?;
        Ok(format!("Wrote {} bytes to '{}'", content.len(), self.path))
      }
      PlanOperation::Delete { .. } => {
        remove_file(&self.path).await?;
        Ok(format!("Removed '{}'", self.path))
      }
    };
  }
}

fn validate_hunk(hunk: &[HunkLine]) -> Result<()> {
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
  return Ok(());
}

fn apply_update(content: &str, hunks: &[Hunk]) -> Result<String> {
  let (has_bom, lines) = split_source(content);
  let trailing_newline = content.ends_with('\n');
  let dominant = dominant_ending(&lines);
  let mut ranges: Vec<(usize, usize, &Hunk)> = Vec::with_capacity(hunks.len());
  let mut search_from = 0usize;
  for hunk in hunks {
    let (old_block, new_block) = hunk_blocks(hunk);
    let has_added = hunk
      .lines
      .iter()
      .any(|line| matches!(line, HunkLine::Added(_)));
    let start = match hunk.anchor.as_deref() {
      Some(anchor) => match lines[search_from..]
        .iter()
        .position(|line| line.text.contains(anchor))
      {
        Some(offset) => search_from + offset,
        None => {
          bail!(
            "No line contains anchor '{anchor}'. Expected block:\n{}",
            format_block(&old_block)
          );
        }
      },
      None => search_from,
    };
    let Some(matches) = find_block(&lines, &old_block, start) else {
      bail!(
        "{}",
        missing_block_message(&lines, &old_block, &new_block, has_added, start)
      );
    };
    if matches.len() > 1 {
      bail!("{}", ambiguous_block_message(&lines, &old_block, &matches));
    }
    let match_start = matches[0];
    let match_end = match_start + old_block.len();
    ranges.push((match_start, match_end, hunk));
    search_from = match_end;
  }

  let mut output: Vec<SourceLine> = Vec::with_capacity(lines.len());
  let mut cursor = 0usize;
  for &(match_start, match_end, hunk) in &ranges {
    output.extend(lines[cursor..match_start].iter().cloned());
    let mut source_index = match_start;
    for line in &hunk.lines {
      match line {
        HunkLine::Context(_) => {
          output.push(lines[source_index].clone());
          source_index += 1;
        }
        HunkLine::Removed(_) => source_index += 1,
        HunkLine::Added(text) => output.push(SourceLine {
          text: text.clone(),
          ending: dominant.to_string(),
        }),
      }
    }
    cursor = match_end;
  }
  output.extend(lines[cursor..].iter().cloned());

  if let Some((last, rest)) = output.split_last_mut() {
    for line in rest {
      if line.ending.is_empty() {
        line.ending = dominant.to_string();
      }
    }
    if trailing_newline {
      if last.ending.is_empty() {
        last.ending = dominant.to_string();
      }
    } else {
      last.ending.clear();
    }
  }

  let mut result = String::new();
  if has_bom && !output.is_empty() {
    result.push('\u{feff}');
  }
  for line in output {
    result.push_str(&line.text);
    result.push_str(&line.ending);
  }
  return Ok(result);
}

fn split_source(content: &str) -> (bool, Vec<SourceLine>) {
  let (has_bom, body) = match content.strip_prefix('\u{feff}') {
    Some(body) => (true, body),
    None => (false, content),
  };
  let mut lines = Vec::new();
  for chunk in body.split_inclusive('\n') {
    let Some(without_newline) = chunk.strip_suffix('\n') else {
      lines.push(SourceLine {
        text: chunk.to_string(),
        ending: String::new(),
      });
      continue;
    };
    if let Some(text) = without_newline.strip_suffix('\r') {
      lines.push(SourceLine {
        text: text.to_string(),
        ending: "\r\n".to_string(),
      });
    } else {
      lines.push(SourceLine {
        text: without_newline.to_string(),
        ending: "\n".to_string(),
      });
    }
  }
  return (has_bom, lines);
}

fn dominant_ending(lines: &[SourceLine]) -> &'static str {
  let mut crlf = 0usize;
  let mut lf = 0usize;
  let mut first: Option<&'static str> = None;
  for line in lines {
    match line.ending.as_str() {
      "\r\n" => {
        crlf += 1;
        first = first.or(Some("\r\n"));
      }
      "\n" => {
        lf += 1;
        first = first.or(Some("\n"));
      }
      _ => {}
    }
  }
  if crlf > lf {
    return "\r\n";
  }
  if lf > crlf {
    return "\n";
  }
  return first.unwrap_or("\n");
}

fn build_write_content(lines: &[String], old_content: Option<&str>) -> String {
  if lines.is_empty() {
    return String::new();
  }
  let (has_bom, ending, trailing_newline) = match old_content {
    Some(old) if !old.is_empty() => {
      let (has_bom, source_lines) = split_source(old);
      (has_bom, dominant_ending(&source_lines), old.ends_with('\n'))
    }
    _ => (false, "\n", true),
  };
  let mut content = String::new();
  if has_bom {
    content.push('\u{feff}');
  }
  content.push_str(&lines.join(ending));
  if trailing_newline {
    content.push_str(ending);
  }
  return content;
}

fn hunk_blocks(hunk: &Hunk) -> (Vec<&str>, Vec<&str>) {
  let mut old_block = Vec::new();
  let mut new_block = Vec::new();
  for line in &hunk.lines {
    match line {
      HunkLine::Context(text) => {
        old_block.push(text.as_str());
        new_block.push(text.as_str());
      }
      HunkLine::Removed(text) => old_block.push(text.as_str()),
      HunkLine::Added(text) => new_block.push(text.as_str()),
    }
  }
  return (old_block, new_block);
}

fn find_block(
  lines: &[SourceLine],
  expected: &[&str],
  from: usize,
) -> Option<Vec<usize>> {
  let exact_source: Vec<&str> =
    lines.iter().map(|line| line.text.as_str()).collect();
  let exact = match_positions(&exact_source, expected, from);
  if !exact.is_empty() {
    return Some(exact);
  }
  let normalized_source: Vec<String> = exact_source
    .iter()
    .map(|line| normalize_text(line))
    .collect();
  let normalized_expected: Vec<String> =
    expected.iter().map(|line| normalize_text(line)).collect();
  let normalized =
    match_positions(&normalized_source, &normalized_expected, from);
  if !normalized.is_empty() {
    return Some(normalized);
  }
  let trimmed_source: Vec<&str> = normalized_source
    .iter()
    .map(|line| line.trim_end())
    .collect();
  let trimmed_expected: Vec<&str> = normalized_expected
    .iter()
    .map(|line| line.trim_end())
    .collect();
  let trimmed = match_positions(&trimmed_source, &trimmed_expected, from);
  if !trimmed.is_empty() {
    return Some(trimmed);
  }
  return None;
}

fn match_positions<T: PartialEq>(
  source: &[T],
  expected: &[T],
  from: usize,
) -> Vec<usize> {
  let length = expected.len();
  if length == 0 || from >= source.len() || source.len() - from < length {
    return Vec::new();
  }
  return source[from..]
    .windows(length)
    .enumerate()
    .filter_map(|(index, window)| (window == expected).then_some(from + index))
    .collect();
}

fn normalize_text(text: &str) -> String {
  return text
    .chars()
    .map(|character| match character {
      '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => '\'',
      '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => '"',
      '\u{2010}' | '\u{2011}' | '\u{2012}' | '\u{2013}' | '\u{2014}'
      | '\u{2015}' | '\u{2212}' => '-',
      '\u{00A0}'
      | '\u{2002}'..='\u{200A}'
      | '\u{202F}'
      | '\u{205F}'
      | '\u{3000}' => ' ',
      _ => character,
    })
    .collect();
}

fn missing_block_message(
  lines: &[SourceLine],
  expected: &[&str],
  new_block: &[&str],
  has_added: bool,
  start: usize,
) -> String {
  if has_added && find_block(lines, new_block, start).is_some() {
    return format!(
      "The new block already appears in the file, so this update may already be applied.\nExpected block:\n{}",
      format_block(expected)
    );
  }
  let mut message = "The file does not contain the expected block.".to_string();
  if let Some(hint) = closest_lines_hint(lines, expected, start) {
    message.push('\n');
    message.push_str(&hint);
  }
  let _ = write!(message, "\nExpected block:\n{}", format_block(expected));
  return message;
}

fn ambiguous_block_message(
  lines: &[SourceLine],
  expected: &[&str],
  matches: &[usize],
) -> String {
  let listed = matches
    .iter()
    .take(MAX_SHOWN_MATCHES)
    .map(|&index| format!("{}: {}", index + 1, snippet(&lines[index].text)))
    .collect::<Vec<_>>()
    .join("\n");
  let mut message = format!(
    "Patch context matches {} locations. Add more context lines to make the match unique.\nMatches:\n{listed}",
    matches.len()
  );
  let remaining = matches.len().saturating_sub(MAX_SHOWN_MATCHES);
  if remaining > 0 {
    let _ = write!(message, "\n... and {remaining} more lines");
  }
  let _ = write!(message, "\nExpected block:\n{}", format_block(expected));
  return message;
}

fn closest_lines_hint(
  lines: &[SourceLine],
  expected: &[&str],
  from: usize,
) -> Option<String> {
  if lines.is_empty() || expected.is_empty() {
    return None;
  }
  let expected_keys: Vec<String> =
    expected.iter().map(|line| line_key(line)).collect();
  let source_keys: Vec<String> =
    lines.iter().map(|line| line_key(&line.text)).collect();
  let start = from.min(lines.len() - 1);
  let mut best_start = start;
  let mut best_score = 0usize;
  for candidate in start..lines.len() {
    let mut score = 0usize;
    for (offset, expected_key) in expected_keys.iter().enumerate() {
      let Some(source_key) = source_keys.get(candidate + offset) else {
        break;
      };
      if !expected_key.is_empty() && expected_key == source_key {
        score += 1;
      }
    }
    if score > best_score {
      best_score = score;
      best_start = candidate;
    }
  }
  let difference =
    expected_keys
      .iter()
      .enumerate()
      .find_map(|(offset, expected_key)| {
        let source_key = source_keys.get(best_start + offset);
        (source_key != Some(expected_key)).then_some(offset)
      });
  let focus = difference
    .map(|offset| best_start + offset)
    .unwrap_or(best_start)
    .min(lines.len() - 1);
  let first = focus.saturating_sub(HINT_CONTEXT_BEFORE);
  let last = (first + MAX_HINT_LINES).min(lines.len());
  let first = last.saturating_sub(MAX_HINT_LINES);
  let header = match difference {
    Some(offset) => format!(
      "Closest lines in the file (line {} differs from expected line {}):",
      focus + 1,
      offset + 1
    ),
    None => "Closest lines in the file:".to_string(),
  };
  let listed = (first..last)
    .map(|index| format!("{}: {}", index + 1, snippet(&lines[index].text)))
    .collect::<Vec<_>>()
    .join("\n");
  return Some(format!("{header}\n{listed}"));
}

fn line_key(text: &str) -> String {
  return normalize_text(text)
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ");
}

fn snippet(text: &str) -> String {
  let trimmed = text.trim();
  if trimmed.chars().count() <= MAX_SNIPPET_CHARS {
    return trimmed.to_string();
  }
  let mut result: String = trimmed.chars().take(MAX_SNIPPET_CHARS).collect();
  result.push_str("...");
  return result;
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
    return "Edit one file with a patch. Read the file first, copy context lines exactly, and include enough lines for a unique match. '*** Update File' takes one or more ordered '@@' hunks. Hunk lines start with a space for context, '-' for removal, or '+' for addition. Text after '@@' is an optional anchor; the hunk search starts at the first line containing it. '*** Write File' takes '+' lines, replaces the file, and creates missing parent directories. '*** Delete File' removes the file and takes no body.";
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
