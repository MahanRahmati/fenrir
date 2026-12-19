use super::ToolCallView;
use crate::tool_manager::tool::parse_tool_params;
use crate::tool_view::TOOL_CALL_ICON;

const SHOW_COMMAND: &str = "show";

pub fn view(arguments: &str) -> Option<ToolCallView> {
  let params = parse_tool_params(arguments);
  let todos = params.get("todos")?;
  let label = if todos.trim() == SHOW_COMMAND {
    String::from("Show todo list")
  } else {
    String::from("Update todo list")
  };
  return Some(ToolCallView {
    icon: TOOL_CALL_ICON,
    label,
    body: Vec::new(),
    show_result: true,
  });
}
