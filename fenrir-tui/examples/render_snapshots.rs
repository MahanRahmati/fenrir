use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use fenrir_core::command::Command;
use fenrir_core::engine::protocol::{SessionStatus, SessionSummary};
use fenrir_core::provider_manager::{Capability, ChatUsage, Model};
use fenrir_core::tool_manager::{
  ToolPreview, ToolPreviewLine, ToolPreviewLineKind,
};
use fenrir_tui::tui::Tui;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::{Buffer, Cell, CellWidth};
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Modifier, Style};
use uuid::Uuid;

const CELL_WIDTH: f32 = 9.0;
const CELL_HEIGHT: f32 = 19.0;
const FONT_SIZE: f32 = 15.0;
const PADDING: f32 = 12.0;
const FONT_FAMILY: &str = "Hack Nerd Font";
const SESSION_NOW: i64 = 1_798_044_000;
const PROJECT_DIR: &str = "~/Projects/fenrir";
const STATUSLINE_DIR: &str =
  "~/Projects/fenrir/fenrir-tui/src/tui/markdown/wrap";
const DEFAULT_FOREGROUND: &str = "#cdd6f4";
const DEFAULT_BACKGROUND: &str = "#080808";

#[tokio::main]
async fn main() {
  let output = std::env::args()
    .nth(1)
    .map(PathBuf::from)
    .unwrap_or_else(|| PathBuf::from("target/snapshot-render"));
  fs::create_dir_all(&output).expect("output directory should be created");

  let scenarios: Vec<(&str, ScenarioBuilder)> = vec![
    ("empty", empty_scenario),
    ("no_sessions", no_sessions_scenario),
    ("conversation", conversation_scenario),
    ("scrolled", scrolled_scenario),
    ("compaction", compaction_scenario),
    ("message_spacing", message_spacing_scenario),
    ("tool_call_states", tool_call_states_scenario),
    ("queued", queued_scenario),
    ("input_wrap", input_wrap_scenario),
    ("statusline", statusline_scenario),
    ("statusline_retry", statusline_retry_scenario),
    ("statusline_retry_closed", statusline_retry_closed_scenario),
    ("sessions_popup", sessions_popup_scenario),
    ("sessions_toggle", sessions_toggle_scenario),
    ("sessions_popup_nav", sessions_popup_nav_scenario),
    ("sessions_popup_scroll", sessions_popup_scroll_scenario),
    ("sessions_popup_unicode", sessions_popup_unicode_scenario),
    ("help_popup", help_popup_scenario),
    ("models_popup", models_popup_scenario),
    ("models_popup_nav", models_popup_nav_scenario),
    ("confirm_popup", confirm_popup_scenario),
    ("completion", completion_scenario),
  ];

  for (name, build) in scenarios {
    for (width, height) in [(120, 40), (80, 24), (40, 40), (40, 24)] {
      let mut scenario = build();
      let mut terminal = Terminal::new(TestBackend::new(width, height))
        .expect("test terminal should be created");
      if scenario.initial_draw {
        terminal
          .draw(|frame| scenario.tui.draw(frame))
          .expect("initial frame should render");
      }
      scenario.run().await;
      terminal
        .draw(|frame| scenario.tui.draw(frame))
        .expect("frame should render");
      let svg = to_svg(terminal.backend().buffer());
      let path = output.join(format!("{name}_{width}x{height}.svg"));
      fs::write(&path, svg).expect("svg should be written");
      println!("{}", path.display());
    }
  }
}

type ScenarioBuilder = fn() -> Scenario;

type ScenarioKey = (KeyCode, KeyModifiers);

fn new_tui(cwd: &str) -> Tui {
  let mut tui = Tui::new(cwd, false, false);
  tui.set_now(SESSION_NOW);
  return tui;
}

struct Scenario {
  tui: Tui,
  keys: Vec<ScenarioKey>,
  inputs: Vec<String>,
  initial_draw: bool,
}

impl Scenario {
  fn new() -> Self {
    return Self {
      tui: new_tui(PROJECT_DIR),
      keys: Vec::new(),
      inputs: Vec::new(),
      initial_draw: false,
    };
  }

  fn with_defaults(mut self) -> Self {
    self.tui.set_persona("default");
    self.tui.set_model("claude-sonnet-4");
    return self;
  }

  fn draw_before_keys(mut self) -> Self {
    self.initial_draw = true;
    return self;
  }

  async fn run(&mut self) {
    for (code, modifiers) in std::mem::take(&mut self.keys) {
      self
        .tui
        .handle_event(Event::Key(KeyEvent::new(code, modifiers)))
        .await;
    }
    for input in std::mem::take(&mut self.inputs) {
      for character in input.chars() {
        self
          .tui
          .handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char(character),
            KeyModifiers::NONE,
          )))
          .await;
      }
    }
  }

  fn input(mut self, text: &str) -> Self {
    self.inputs.push(text.to_string());
    return self;
  }

  fn key(mut self, code: KeyCode, modifiers: KeyModifiers) -> Self {
    self.keys.push((code, modifiers));
    return self;
  }
}

fn seconds_ago(seconds: i64) -> i64 {
  return SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|duration| duration.as_secs() as i64 - seconds)
    .unwrap_or(0);
}

fn sessions() -> Vec<SessionSummary> {
  let entries = [
    ("Improve fenrir-tui layout", SessionStatus::Working, 0),
    ("Fix sidebar truncation", SessionStatus::Idle, 240),
    (
      "Review tool preview rendering",
      SessionStatus::AwaitingApproval,
      900,
    ),
    ("Untitled Session", SessionStatus::Completed, 3_600),
    ("Add session title sync", SessionStatus::Idle, 86_400),
    ("Database migration checks", SessionStatus::Idle, 172_800),
    ("Refactor markdown wrapping", SessionStatus::Idle, 259_200),
    (
      "Prompt history restoration",
      SessionStatus::Completed,
      345_600,
    ),
    ("Provider error messages", SessionStatus::Idle, 432_000),
    ("Subagent statusline counter", SessionStatus::Idle, 518_400),
  ];
  return entries
    .iter()
    .map(|(title, status, age)| SessionSummary {
      id: Uuid::from_u128(title.len() as u128 + *age as u128 + 7),
      parent_id: None,
      title: Some((*title).to_string()),
      created_at: SESSION_NOW - age - 3_600,
      last_interaction: SESSION_NOW - age,
      status: *status,
    })
    .collect();
}

fn patch_preview() -> ToolPreview {
  return ToolPreview::with_summary(
    vec![
      ToolPreviewLine::numbered(
        ToolPreviewLineKind::Context,
        38,
        "let title = truncate(session.title, width);",
      ),
      ToolPreviewLine::numbered(
        ToolPreviewLineKind::Removed,
        39,
        "let timestamp = format_timestamp(session.last_interaction);",
      ),
      ToolPreviewLine::numbered(
        ToolPreviewLineKind::Added,
        39,
        "let timestamp = truncate(",
      ),
      ToolPreviewLine::numbered(
        ToolPreviewLineKind::Added,
        40,
        "  &format_timestamp(session.last_interaction),",
      ),
      ToolPreviewLine::numbered(ToolPreviewLineKind::Added, 41, "  width,"),
      ToolPreviewLine::numbered(ToolPreviewLineKind::Added, 42, ");"),
    ],
    "+4 -1",
  );
}

fn fill_conversation(tui: &mut Tui) {
  tui.add_message(
    "The sidebar truncates timestamps with the title width. Can you fix it?"
      .to_string(),
  );
  tui.ensure_reasoning_line();
  tui.append_to_last_message(
    "The title and timestamp share the same width limit. The timestamp needs \
     its own width calculation before formatting.",
  );
  tui.finish_reasoning();
  tui.ensure_content_line();
  tui.append_to_last_message(
    "I found the truncation in `sessions_sidebar.rs`.\n\n\
     The timestamp line reuses the title width, so long titles also clip the \
     timestamp. I will give each line its own width and add a helper.\n\n\
     - Keep the status icon column intact\n\
     - Truncate the title to fit two lines? No, one line with an ellipsis\n\
     - Leave the timestamp at its natural width\n\n\
     ```rust\n\
     let timestamp = truncate(\n\
       &format_timestamp(session.last_interaction),\n\
       width,\n\
     );\n\
     ```",
  );
  tui.add_tool_call(
    "call-1".to_string(),
    "patch_file".to_string(),
    r#"{"path":"fenrir-tui/src/tui/sessions_sidebar.rs","patch":"*** Update File\n@@ let title = truncate(session.title, width);\n let title = truncate(session.title, width);\n-let timestamp = format_timestamp(session.last_interaction);\n+let timestamp = truncate(\n+  &format_timestamp(session.last_interaction),\n+  width,\n+);"}"#.to_string(),
    Some(patch_preview()),
  );
  tui.add_tool_result(
    "call-1".to_string(),
    "Updated 'fenrir-tui/src/tui/sessions_sidebar.rs'".to_string(),
    false,
  );
  tui.add_tool_call(
    "call-2".to_string(),
    "shell".to_string(),
    r#"{"program":"cargo","args":["test","-p","fenrir-tui"]}"#.to_string(),
    None,
  );
  tui.add_tool_result(
    "call-2".to_string(),
    "error: could not compile `fenrir-tui`".to_string(),
    true,
  );
  tui.ensure_content_line();
  tui.append_to_last_message(
    "The edit applied, but the build still fails on a borrowed value. I am \
     checking the call site next.",
  );
  tui.ensure_reasoning_line();
  tui.append_to_last_message(
    "Need to inspect the borrow in the loop before changing the helper.",
  );
}

fn empty_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  scenario.tui.update_sessions(sessions());
  return scenario;
}

fn no_sessions_scenario() -> Scenario {
  let scenario = Scenario::new().with_defaults();
  return scenario;
}

fn conversation_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  let all_sessions = sessions();
  scenario.tui.update_sessions(all_sessions.clone());
  scenario.tui.sync_session(&all_sessions[0]);
  fill_conversation(&mut scenario.tui);
  scenario.tui.set_processing(true);
  scenario.tui.start_working(seconds_ago(12));
  scenario.tui.set_usage(
    Some(ChatUsage {
      prompt_tokens: 47_200,
    }),
    Some(200_000),
  );
  scenario.tui.update_subagents(1);
  scenario.input("Also check how the status line behaves on narrow terminals")
}

fn scrolled_scenario() -> Scenario {
  let scenario = conversation_scenario();
  return scenario.key(KeyCode::PageUp, KeyModifiers::NONE);
}

fn compaction_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  let all_sessions = sessions();
  scenario.tui.update_sessions(all_sessions.clone());
  scenario.tui.sync_session(&all_sessions[0]);
  scenario
    .tui
    .add_message("Summarize what we changed so far.".to_string());
  scenario.tui.ensure_content_line();
  scenario.tui.append_to_last_message(
    "I will write a short summary of the completed work.",
  );
  scenario.tui.add_summary(
    "Earlier conversation was compacted.\n\n- Sidebar widths fixed\n- Tool previews aligned\n- Tests passing".to_string(),
  );
  scenario.tui.update_queued_messages(vec![
    "Add a test for long session titles".to_string(),
    "Check the status line on 80 columns".to_string(),
  ]);
  return scenario;
}

fn statusline_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  scenario.tui = new_tui(STATUSLINE_DIR);
  scenario.tui.set_persona("default");
  scenario.tui.set_model("claude-sonnet-4");
  scenario.tui.set_image_model("Z-Image Turbo");
  scenario.tui.set_tts_model("Kokoro 82M");
  let all_sessions = sessions();
  scenario.tui.update_sessions(all_sessions.clone());
  scenario.tui.sync_session(&all_sessions[0]);
  scenario.tui.set_processing(true);
  scenario.tui.start_working(seconds_ago(12));
  scenario.tui.set_usage(
    Some(ChatUsage {
      prompt_tokens: 47_200,
    }),
    Some(200_000),
  );
  scenario.tui.update_subagents(1);
  return scenario;
}

fn statusline_retry_scenario() -> Scenario {
  let mut scenario = statusline_scenario();
  scenario.tui.set_retrying(2, 5, 8);
  return scenario;
}

fn statusline_retry_closed_scenario() -> Scenario {
  let mut scenario =
    statusline_retry_scenario().key(KeyCode::Char('b'), KeyModifiers::CONTROL);
  scenario.tui.set_retrying(2, 5, 8);
  return scenario;
}

fn extended_sessions() -> Vec<SessionSummary> {
  let mut all_sessions = sessions();
  for index in 0..6 {
    let mut extra = all_sessions[index].clone();
    extra.id = Uuid::from_u128(1000 + index as u128);
    extra.title = Some(format!("Archived session {}", index + 1));
    extra.last_interaction =
      all_sessions[index].last_interaction - (index as i64 + 1) * 1_000;
    all_sessions.push(extra);
  }
  return all_sessions;
}

fn sessions_toggle_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  let all_sessions = sessions();
  scenario.tui.update_sessions(all_sessions.clone());
  scenario.tui.sync_session(&all_sessions[0]);
  let scenario = scenario.draw_before_keys();
  return scenario.key(KeyCode::Char('b'), KeyModifiers::CONTROL);
}

fn sessions_popup_scroll_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  let all_sessions = extended_sessions();
  scenario.tui.update_sessions(all_sessions.clone());
  let current = all_sessions[2].id;
  scenario
    .tui
    .open_sessions_popup(all_sessions, Some(current));
  return scenario;
}

fn sessions_popup_unicode_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  let mut all_sessions = sessions();
  all_sessions[0].title = Some("修复侧边栏截断".to_string());
  all_sessions[1].title = Some("Café résumé 更新".to_string());
  scenario.tui.update_sessions(all_sessions.clone());
  let current = all_sessions[1].id;
  scenario
    .tui
    .open_sessions_popup(all_sessions, Some(current));
  return scenario;
}

fn queued_scenario() -> Scenario {
  let mut scenario = conversation_scenario();
  scenario.tui.update_queued_messages(vec![
    "Add a test for long session titles".to_string(),
    "Check the status line on 80 columns".to_string(),
  ]);
  return scenario;
}

fn message_spacing_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  let all_sessions = sessions();
  scenario.tui.update_sessions(all_sessions.clone());
  scenario.tui.sync_session(&all_sessions[0]);
  scenario.tui.add_message(
    "The sidebar clips timestamps when titles are long. Can you fix it?"
      .to_string(),
  );
  scenario.tui.ensure_content_line();
  scenario.tui.append_to_last_message(
    "I will give the title and timestamp their own widths.",
  );
  scenario.tui.add_tool_call(
    "call-spacing".to_string(),
    "patch_file".to_string(),
    r#"{"path":"fenrir-tui/src/tui/sessions_sidebar.rs","patch":"*** Update File\n@@ let title = truncate(session.title, width);\n let title = truncate(session.title, width);\n-let timestamp = format_timestamp(session.last_interaction);\n+let timestamp = truncate(\n+  &format_timestamp(session.last_interaction),\n+  width,\n+);"}"#.to_string(),
    Some(patch_preview()),
  );
  scenario.tui.add_tool_result(
    "call-spacing".to_string(),
    "Updated 'fenrir-tui/src/tui/sessions_sidebar.rs'".to_string(),
    false,
  );
  scenario
    .tui
    .add_message("Add a test for long titles too.".to_string());
  scenario.tui.ensure_content_line();
  scenario.tui.append_to_last_message(
    "I will add a test that covers a long session title.",
  );
  return scenario;
}

fn input_wrap_scenario() -> Scenario {
  let mut scenario = conversation_scenario();
  scenario.inputs.clear();
  return scenario.input(
    "Check how the input wraps long sentences without breaking words in the middle of a line.",
  );
}

fn sessions_popup_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  let all_sessions = sessions();
  scenario.tui.update_sessions(all_sessions.clone());
  let current = all_sessions[2].id;
  scenario
    .tui
    .open_sessions_popup(all_sessions, Some(current));
  return scenario;
}

fn tool_call_states_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  let all_sessions = sessions();
  scenario.tui.update_sessions(all_sessions.clone());
  scenario.tui.sync_session(&all_sessions[0]);
  scenario
    .tui
    .add_message("Check the tool call states.".to_string());
  scenario.tui.add_tool_call(
    "call-pending".to_string(),
    "read_file".to_string(),
    r#"{"path":"src/main.rs"}"#.to_string(),
    None,
  );
  scenario.tui.add_tool_call(
    "call-success".to_string(),
    "find_text".to_string(),
    r#"{"pattern":"tool"}"#.to_string(),
    None,
  );
  scenario.tui.add_tool_result(
    "call-success".to_string(),
    "src/main.rs:10:fn tool() {}".to_string(),
    false,
  );
  scenario.tui.add_tool_call(
    "call-error".to_string(),
    "shell".to_string(),
    r#"{"program":"cargo","args":["test"]}"#.to_string(),
    None,
  );
  scenario.tui.add_tool_result(
    "call-error".to_string(),
    "error: could not compile `fenrir-tui`".to_string(),
    true,
  );
  return scenario;
}

fn models_popup_nav_scenario() -> Scenario {
  let mut scenario = models_popup_scenario();
  scenario = scenario.key(KeyCode::Down, KeyModifiers::NONE);
  return scenario;
}

fn sessions_popup_nav_scenario() -> Scenario {
  let mut scenario = sessions_popup_scenario();
  scenario = scenario.key(KeyCode::Down, KeyModifiers::NONE);
  return scenario;
}

fn help_popup_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  scenario.tui.open_help_popup(Command::catalog());
  return scenario;
}

fn models_popup_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  let models = vec![
    Model {
      provider: "anthropic".to_string(),
      name: "claude-sonnet-4-20250514".to_string(),
      alias: Some("claude-sonnet-4".to_string()),
      image_generation: false,
      tts: false,
    },
    Model {
      provider: "anthropic".to_string(),
      name: "claude-opus-4-20250514".to_string(),
      alias: Some("claude-opus-4".to_string()),
      image_generation: false,
      tts: false,
    },
    Model {
      provider: "openai".to_string(),
      name: "gpt-5".to_string(),
      alias: None,
      image_generation: false,
      tts: false,
    },
    Model {
      provider: "openrouter".to_string(),
      name: "deepseek/deepseek-r1".to_string(),
      alias: Some("deepseek-r1".to_string()),
      image_generation: false,
      tts: false,
    },
  ];
  scenario.tui.open_models_popup(
    Capability::Chat,
    models.clone(),
    Some(models[2].clone()),
  );
  return scenario;
}

fn confirm_popup_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  scenario.tui.add_message(
    "Clean the build artifacts and rerun the test suite.".to_string(),
  );
  scenario.tui.add_tool_call(
    "call-approval".to_string(),
    "shell".to_string(),
    r#"{"program":"rm","args":["-rf","target"]}"#.to_string(),
    None,
  );
  scenario.tui.open_confirm_popup(format!(
    "Allow `shell` to run `rm -rf target` in {PROJECT_DIR}? This deletes all \
     build artifacts for the workspace."
  ));
  return scenario;
}

fn completion_scenario() -> Scenario {
  let mut scenario = Scenario::new().with_defaults();
  scenario.tui.add_message("Hello".to_string());
  return scenario.input("/");
}

fn to_svg(buffer: &Buffer) -> String {
  let area = buffer.area;
  let width = area.width as f32 * CELL_WIDTH + PADDING * 2.0;
  let height = area.height as f32 * CELL_HEIGHT + PADDING * 2.0;
  let mut svg = String::new();
  let _ = writeln!(
    svg,
    "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" \
     height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
  );
  let _ = writeln!(
    svg,
    "<rect width=\"{width}\" height=\"{height}\" fill=\"{DEFAULT_BACKGROUND}\"/>"
  );
  let _ = writeln!(
    svg,
    "<g transform=\"translate({PADDING} {PADDING})\" \
     font-family=\"{FONT_FAMILY}\" font-size=\"{FONT_SIZE}\" \
     xml:space=\"preserve\">"
  );
  for row in 0..area.height {
    render_row_svg(&mut svg, buffer, row);
  }
  svg.push_str("</g>\n</svg>\n");
  return svg;
}

fn render_row_svg(svg: &mut String, buffer: &Buffer, row: u16) {
  let area = buffer.area;
  let y = row as f32 * CELL_HEIGHT;
  let mut column = 0;
  while column < area.width {
    let cell = &buffer[(area.x + column, area.y + row)];
    let width = cell_width(cell);
    if width == 0 {
      column += 1;
      continue;
    }
    if width > 1 {
      render_cells_svg(svg, y, column, width, cell.symbol(), cell.style());
      column += width;
      continue;
    }
    let style = cell.style();
    let start = column;
    let mut text = String::new();
    while column < area.width {
      let cell = &buffer[(area.x + column, area.y + row)];
      if cell.style() != style {
        break;
      }
      let width = cell_width(cell);
      if width == 0 {
        column += 1;
        continue;
      }
      if width != 1 {
        break;
      }
      text.push_str(cell.symbol());
      column += 1;
    }
    render_cells_svg(svg, y, start, column - start, &text, style);
  }
}

fn render_cells_svg(
  svg: &mut String,
  y: f32,
  column: u16,
  width: u16,
  text: &str,
  style: Style,
) {
  let (foreground, background) = colors(style);
  if background != DEFAULT_BACKGROUND {
    let _ = writeln!(
      svg,
      "<rect x=\"{}\" y=\"{y}\" width=\"{}\" height=\"{CELL_HEIGHT}\" fill=\"{background}\"/>",
      column as f32 * CELL_WIDTH,
      width as f32 * CELL_WIDTH,
    );
  }
  if !text.trim().is_empty() {
    let attributes = text_attributes(style, foreground);
    let _ = writeln!(
      svg,
      "<text x=\"{}\" y=\"{}\"{attributes}>{}</text>",
      column as f32 * CELL_WIDTH,
      y + CELL_HEIGHT - 5.0,
      escape_xml(text)
    );
  }
}

fn cell_width(cell: &Cell) -> u16 {
  return cell.symbol().cell_width();
}

fn colors(style: Style) -> (String, String) {
  let reversed = style.add_modifier.contains(Modifier::REVERSED);
  let foreground =
    color_hex(style.fg.unwrap_or(Color::Reset), DEFAULT_FOREGROUND);
  let background =
    color_hex(style.bg.unwrap_or(Color::Reset), DEFAULT_BACKGROUND);
  if reversed {
    return (background, foreground);
  }
  return (foreground, background);
}

fn text_attributes(style: Style, foreground: String) -> String {
  let modifiers = style.add_modifier - style.sub_modifier;
  let mut attributes = format!(" fill=\"{foreground}\"");
  if modifiers.contains(Modifier::BOLD) {
    attributes.push_str(" font-weight=\"bold\"");
  }
  if modifiers.contains(Modifier::ITALIC) {
    attributes.push_str(" font-style=\"italic\"");
  }
  if modifiers.contains(Modifier::DIM) {
    attributes.push_str(" fill-opacity=\"0.65\"");
  }
  let mut decorations = Vec::new();
  if modifiers.contains(Modifier::UNDERLINED) {
    decorations.push("underline");
  }
  if modifiers.contains(Modifier::CROSSED_OUT) {
    decorations.push("line-through");
  }
  if !decorations.is_empty() {
    let _ =
      write!(attributes, " text-decoration=\"{}\"", decorations.join(" "));
  }
  return attributes;
}

fn color_hex(color: Color, default: &str) -> String {
  return match color {
    Color::Reset => default.to_string(),
    Color::Black => ansi_hex(0).to_string(),
    Color::Red => ansi_hex(1).to_string(),
    Color::Green => ansi_hex(2).to_string(),
    Color::Yellow => ansi_hex(3).to_string(),
    Color::Blue => ansi_hex(4).to_string(),
    Color::Magenta => ansi_hex(5).to_string(),
    Color::Cyan => ansi_hex(6).to_string(),
    Color::Gray => ansi_hex(7).to_string(),
    Color::DarkGray => ansi_hex(8).to_string(),
    Color::LightRed => ansi_hex(9).to_string(),
    Color::LightGreen => ansi_hex(10).to_string(),
    Color::LightYellow => ansi_hex(11).to_string(),
    Color::LightBlue => ansi_hex(12).to_string(),
    Color::LightMagenta => ansi_hex(13).to_string(),
    Color::LightCyan => ansi_hex(14).to_string(),
    Color::White => ansi_hex(15).to_string(),
    Color::Indexed(index) => ansi_hex(index).to_string(),
    Color::Rgb(red, green, blue) => format!("#{red:02x}{green:02x}{blue:02x}"),
  };
}

fn ansi_hex(index: u8) -> &'static str {
  return match index {
    0 => "#45475a",
    1 => "#f38ba8",
    2 => "#a6e3a1",
    3 => "#f9e2af",
    4 => "#89b4fa",
    5 => "#f5c2e7",
    6 => "#94e2d5",
    7 => "#a6adc8",
    8 => "#585b70",
    9 => "#f37799",
    10 => "#89d88b",
    11 => "#ebd391",
    12 => "#74a8fc",
    13 => "#f2aede",
    14 => "#6bd7ca",
    15 => "#bac2de",
    _ => DEFAULT_FOREGROUND,
  };
}

fn escape_xml(text: &str) -> String {
  return text
    .replace('&', "&amp;")
    .replace('<', "&lt;")
    .replace('>', "&gt;");
}
