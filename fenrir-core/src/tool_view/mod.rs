mod browser;
mod control_keyboard;
mod date_time;
mod find_file;
mod find_text;
mod generate_image;
mod generate_speech;
mod git;
mod goal_check;
mod list_directories;
mod music;
mod notify;
mod patch_file;
mod plan;
mod project_context;
mod read_file;
mod screenshot;
mod shell;
mod skill;
mod subagent;
mod todo_list;
mod weather;
mod web_fetch;
mod web_search;

use crate::tool_manager::{
  BROWSER_TOOL_NAME, CONTROL_KEYBOARD_TOOL_NAME, DATE_TIME_TOOL_NAME,
  FIND_FILE_TOOL_NAME, FIND_TEXT_TOOL_NAME, GENERATE_IMAGE_TOOL_NAME,
  GENERATE_SPEECH_TOOL_NAME, GIT_TOOL_NAME, GOAL_CHECK_TOOL_NAME,
  LIST_DIRECTORIES_TOOL_NAME, MUSIC_TOOL_NAME, NOTIFY_TOOL_NAME,
  PATCH_FILE_TOOL_NAME, PLAN_TOOL_NAME, PROJECT_CONTEXT_TOOL_NAME,
  READ_FILE_TOOL_NAME, SCREENSHOT_TOOL_NAME, SHELL_TOOL_NAME, SKILL_TOOL_NAME,
  SUBAGENT_TOOL_NAME, TODO_LIST_TOOL_NAME, ToolPreview, ToolPreviewLine,
  WEATHER_TOOL_NAME, WEB_FETCH_TOOL_NAME, WEB_SEARCH_TOOL_NAME,
};

pub const TOOL_CALL_ICON: &str = "●";

#[derive(Debug, PartialEq)]
pub struct ToolCallView {
  pub icon: &'static str,
  pub label: String,
  pub body: Vec<ToolPreviewLine>,
  pub show_result: bool,
}

impl Default for ToolCallView {
  fn default() -> Self {
    return Self {
      icon: TOOL_CALL_ICON,
      label: String::new(),
      body: Vec::new(),
      show_result: false,
    };
  }
}

pub fn tool_call_view(
  name: &str,
  arguments: &str,
  preview: Option<&ToolPreview>,
) -> ToolCallView {
  let view = match name {
    BROWSER_TOOL_NAME => browser::view(arguments),
    CONTROL_KEYBOARD_TOOL_NAME => control_keyboard::view(arguments),
    DATE_TIME_TOOL_NAME => date_time::view(arguments),
    FIND_FILE_TOOL_NAME => find_file::view(arguments),
    FIND_TEXT_TOOL_NAME => find_text::view(arguments),
    GENERATE_IMAGE_TOOL_NAME => generate_image::view(arguments),
    GENERATE_SPEECH_TOOL_NAME => generate_speech::view(arguments),
    GIT_TOOL_NAME => git::view(arguments),
    GOAL_CHECK_TOOL_NAME => goal_check::view(arguments),
    LIST_DIRECTORIES_TOOL_NAME => list_directories::view(arguments),
    MUSIC_TOOL_NAME => music::view(arguments),
    NOTIFY_TOOL_NAME => notify::view(arguments),
    PATCH_FILE_TOOL_NAME => patch_file::view(arguments, preview),
    PLAN_TOOL_NAME => plan::view(arguments),
    PROJECT_CONTEXT_TOOL_NAME => project_context::view(arguments),
    READ_FILE_TOOL_NAME => read_file::view(arguments),
    SCREENSHOT_TOOL_NAME => screenshot::view(arguments),
    SHELL_TOOL_NAME => shell::view(arguments),
    SKILL_TOOL_NAME => skill::view(arguments),
    SUBAGENT_TOOL_NAME => subagent::view(arguments),
    TODO_LIST_TOOL_NAME => todo_list::view(arguments),
    WEATHER_TOOL_NAME => weather::view(arguments),
    WEB_FETCH_TOOL_NAME => web_fetch::view(arguments),
    WEB_SEARCH_TOOL_NAME => web_search::view(arguments),
    _ => {
      return ToolCallView {
        icon: TOOL_CALL_ICON,
        label: name.to_string(),
        body: Vec::new(),
        show_result: true,
      };
    }
  };
  return view.unwrap_or_else(|| ToolCallView {
    icon: TOOL_CALL_ICON,
    label: name.to_string(),
    body: vec![ToolPreviewLine::warning("Invalid or missing arguments")],
    show_result: false,
  });
}

pub fn tool_result_boxed(name: &str) -> bool {
  return name == SHELL_TOOL_NAME;
}

pub fn tool_result_label(
  name: &str,
  view: &ToolCallView,
  result: &str,
) -> Option<String> {
  return match name {
    BROWSER_TOOL_NAME => browser::result_label(view, result),
    DATE_TIME_TOOL_NAME => date_time::result_label(view, result),
    FIND_FILE_TOOL_NAME => find_file::result_label(view, result),
    FIND_TEXT_TOOL_NAME => find_text::result_label(view, result),
    GENERATE_IMAGE_TOOL_NAME => generate_image::result_label(view, result),
    GENERATE_SPEECH_TOOL_NAME => generate_speech::result_label(view, result),
    LIST_DIRECTORIES_TOOL_NAME => list_directories::result_label(view, result),
    READ_FILE_TOOL_NAME => read_file::result_label(view, result),
    SCREENSHOT_TOOL_NAME => screenshot::result_label(view, result),
    WEATHER_TOOL_NAME => weather::result_label(view, result),
    WEB_SEARCH_TOOL_NAME => web_search::result_label(view, result),
    _ => None,
  };
}
