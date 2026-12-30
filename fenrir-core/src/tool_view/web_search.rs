use super::ToolCallView;
use crate::tool_manager::tool::parse_tool_params;
use crate::tool_view::TOOL_CALL_ICON;

const ACTION_SEARCH: &str = "search";
const ACTION_ENGINES: &str = "engines";
const LIST_ENGINES_LABEL: &str = "List engines";
const ENABLED_ENGINES_HEADER: &str = "Enabled search engines:";
const NO_ENGINES: &str = "No enabled search engines found.";

pub fn view(arguments: &str) -> Option<ToolCallView> {
  let params = parse_tool_params(arguments);
  let action = params.get("action")?.trim();
  let label = match action {
    ACTION_SEARCH => {
      let query = params.get("query")?.trim();
      if query.is_empty() {
        return None;
      }
      format!("Search \"{query}\"")
    }
    ACTION_ENGINES => LIST_ENGINES_LABEL.to_string(),
    _ => return None,
  };
  return Some(ToolCallView {
    icon: TOOL_CALL_ICON,
    label,
    body: Vec::new(),
    show_result: false,
  });
}

pub fn result_label(view: &ToolCallView, result: &str) -> Option<String> {
  if view.label == LIST_ENGINES_LABEL {
    let names: Vec<&str> = if result.trim() == NO_ENGINES {
      Vec::new()
    } else {
      result
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && *line != ENABLED_ENGINES_HEADER)
        .map(|line| line.split_once(" (!").map_or(line, |(name, _)| name))
        .collect()
    };
    if names.is_empty() {
      return Some(format!("{LIST_ENGINES_LABEL} (none)"));
    }
    return Some(format!("{LIST_ENGINES_LABEL} ({})", names.join(", ")));
  }
  let count = result
    .lines()
    .filter(|line| is_numbered_result(line))
    .count();
  let suffix = if count == 1 { "result" } else { "results" };
  return Some(format!("{} ({count} {suffix})", view.label));
}

fn is_numbered_result(line: &str) -> bool {
  let Some((number, _)) = line.split_once(". ") else {
    return false;
  };
  return !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
}
