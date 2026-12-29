use super::ToolCallView;
use crate::tool_manager::task_summary;
use crate::tool_manager::tool::parse_tool_params;
use crate::tool_view::TOOL_CALL_ICON;

const SAVED_PREFIX: &str = "Image saved to @";

pub fn view(arguments: &str) -> Option<ToolCallView> {
  let params = parse_tool_params(arguments);
  let prompt = task_summary(params.get("prompt")?);
  if prompt.is_empty() {
    return None;
  }
  return Some(ToolCallView {
    icon: TOOL_CALL_ICON,
    label: format!("Generate image: {prompt}"),
    body: Vec::new(),
    show_result: false,
  });
}

pub fn result_label(view: &ToolCallView, result: &str) -> Option<String> {
  let path = result.trim().strip_prefix(SAVED_PREFIX)?;
  if path.is_empty() {
    return None;
  }
  return Some(format!("{}: {path}", view.label));
}
