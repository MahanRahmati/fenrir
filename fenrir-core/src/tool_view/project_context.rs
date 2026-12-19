use super::ToolCallView;
use crate::tool_view::TOOL_CALL_ICON;

pub fn view(_arguments: &str) -> Option<ToolCallView> {
  return Some(ToolCallView {
    icon: TOOL_CALL_ICON,
    label: String::from("Project context"),
    body: Vec::new(),
    show_result: false,
  });
}
