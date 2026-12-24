use super::ToolCallView;
use crate::mentions::{PathKind, classify_path};
use crate::tool_manager::tool::parse_tool_params;
use crate::tool_view::TOOL_CALL_ICON;

const PAGE_SEPARATOR: &str = " of ";

pub fn view(arguments: &str) -> Option<ToolCallView> {
  let params = parse_tool_params(arguments);
  let path = params.get("path")?.trim_start_matches('@');
  if path.is_empty() {
    return None;
  }
  let label = match classify_path(path) {
    Some(PathKind::Pdf) => {
      let page = params.get("page")?.trim().parse::<u32>().ok()?;
      format!("Read {path} page {page}")
    }
    Some(PathKind::Image) => format!("Read {path}"),
    _ => match (params.get("start_line"), params.get("end_line")) {
      (Some(start), Some(end)) => {
        format!("Read {path} lines {start}-{end}")
      }
      (Some(start), None) => format!("Read {path} from line {start}"),
      (None, Some(end)) => format!("Read {path} through line {end}"),
      (None, None) => format!("Read {path}"),
    },
  };
  return Some(ToolCallView {
    icon: TOOL_CALL_ICON,
    label,
    body: Vec::new(),
    show_result: false,
  });
}

pub fn result_label(view: &ToolCallView, result: &str) -> Option<String> {
  if !view.label.contains(" page ") {
    return None;
  }
  let total = result
    .trim()
    .strip_suffix(')')?
    .rsplit_once(PAGE_SEPARATOR)?
    .1
    .parse::<u32>()
    .ok()?;
  return Some(format!("{} of {total}", view.label));
}
