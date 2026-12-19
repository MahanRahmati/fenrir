use super::ToolCallView;
use crate::tool_manager::format_command;
use crate::tool_manager::tool::parse_tool_params;
use crate::tool_view::TOOL_CALL_ICON;

pub fn view(arguments: &str) -> Option<ToolCallView> {
  let params = parse_tool_params(arguments);
  let program = params.get("program")?;
  if program.trim().is_empty() {
    return None;
  }
  let command = format_command(&params);
  return Some(ToolCallView {
    icon: TOOL_CALL_ICON,
    label: format!("Run {command:?}"),
    body: Vec::new(),
    show_result: true,
  });
}
