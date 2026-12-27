use super::ToolCallView;
use crate::tool_manager::tool::parse_tool_params;
use crate::tool_view::TOOL_CALL_ICON;

pub fn view(arguments: &str) -> Option<ToolCallView> {
  let params = parse_tool_params(arguments);
  let url = params.get("url")?.trim();
  if url.is_empty() {
    return None;
  }
  return Some(ToolCallView {
    icon: TOOL_CALL_ICON,
    label: format!("Fetch {url}"),
    body: Vec::new(),
    show_result: false,
  });
}
