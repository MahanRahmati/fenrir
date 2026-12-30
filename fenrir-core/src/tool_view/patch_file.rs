use super::ToolCallView;
use crate::tool_manager::tool::parse_tool_params;
use crate::tool_manager::{ToolPreview, ToolPreviewLine, ToolPreviewLineKind};
use crate::tool_view::TOOL_CALL_ICON;

const UPDATE_HEADER: &str = "*** Update File";
const WRITE_HEADER: &str = "*** Write File";
const DELETE_HEADER: &str = "*** Delete File";

pub fn view(
  arguments: &str,
  preview: Option<&ToolPreview>,
) -> Option<ToolCallView> {
  let params = parse_tool_params(arguments);
  let path = params.get("path")?;
  if path.is_empty() {
    return None;
  }
  let patch = params.get("patch")?;
  let header = patch.lines().next()?;
  let header = match header.split_once(':') {
    Some((name, _)) => name.trim_end(),
    None => header,
  };
  let label = match header {
    UPDATE_HEADER => {
      let summary = preview
        .and_then(|preview| preview.summary.clone())
        .unwrap_or_else(|| fallback_summary(patch));
      format!("Patch {path}: {summary}")
    }
    WRITE_HEADER => format!("Write {path}"),
    DELETE_HEADER => format!("Delete {path}"),
    _ => return None,
  };
  let body = match preview {
    Some(preview) => preview.lines.clone(),
    None => fallback_body(header, patch),
  };
  return Some(ToolCallView {
    icon: TOOL_CALL_ICON,
    label,
    body,
    show_result: false,
  });
}

fn fallback_summary(patch: &str) -> String {
  let mut added = 0;
  let mut removed = 0;
  for line in patch.lines().skip(1) {
    if line.starts_with('+') {
      added += 1;
    } else if line.starts_with('-') {
      removed += 1;
    }
  }
  return match (added, removed) {
    (added, 0) => format!("+{added}"),
    (0, removed) => format!("-{removed}"),
    (added, removed) => format!("+{added} -{removed}"),
  };
}

fn fallback_body(header: &str, patch: &str) -> Vec<ToolPreviewLine> {
  if header == UPDATE_HEADER {
    return vec![ToolPreviewLine::warning("Preview unavailable")];
  }
  if header == WRITE_HEADER {
    let content: Vec<&str> = patch
      .lines()
      .skip(1)
      .filter_map(|line| line.strip_prefix('+'))
      .collect();
    if content.is_empty() {
      return vec![ToolPreviewLine::plain("(empty file)")];
    }
    return content
      .into_iter()
      .enumerate()
      .map(|(index, line)| {
        ToolPreviewLine::numbered(ToolPreviewLineKind::Plain, index + 1, line)
      })
      .collect();
  }
  return Vec::new();
}
