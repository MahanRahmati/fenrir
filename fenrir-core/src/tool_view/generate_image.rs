use super::ToolCallView;
use crate::tool_manager::task_summary;
use crate::tool_manager::tool::{ToolParams, parse_tool_params};
use crate::tool_view::TOOL_CALL_ICON;

const SAVED_PREFIX: &str = "Image saved to @";

pub fn view(arguments: &str) -> Option<ToolCallView> {
  let params = parse_tool_params(arguments);
  let prompt = task_summary(params.get("prompt")?);
  if prompt.is_empty() {
    return None;
  }
  let references = reference_count(&params);
  let label = match references {
    0 => format!("Generate image: {prompt}"),
    1 => format!("Generate image from 1 reference: {prompt}"),
    count => format!("Generate image from {count} references: {prompt}"),
  };
  return Some(ToolCallView {
    icon: TOOL_CALL_ICON,
    label,
    body: Vec::new(),
    show_result: false,
  });
}

fn reference_count(params: &ToolParams) -> usize {
  let Some(raw) = params.get("reference_images") else {
    return 0;
  };
  return serde_json::from_str::<Vec<String>>(raw)
    .map(|paths| paths.len())
    .unwrap_or(0);
}

pub fn result_label(view: &ToolCallView, result: &str) -> Option<String> {
  let path = result.trim().strip_prefix(SAVED_PREFIX)?;
  if path.is_empty() {
    return None;
  }
  return Some(format!("{}: {path}", view.label));
}
