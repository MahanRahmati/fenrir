use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::tui::input::Input;
use crate::tui::popup;
use crate::tui::view::ContentAreas;
use crate::tui::{horizontal_padding, is_narrow};

const ORIENTATION_HEIGHT: u16 = 7;
const ORIENTATION_GAP: u16 = 1;

const LOGO_LINES: [&str; 5] = [
  r"    ______                    _",
  r"   / ____/___   ____   _____ (_)_____",
  r"  / /_   / _ \ / __ \ / ___// // ___/",
  r" / __/  /  __// / / // /   / // /",
  r"/_/     \___//_/ /_//_/   /_//_/",
];

pub fn layout(area: Rect, input: &mut Input) -> ContentAreas {
  let box_width = if is_narrow(area.width) {
    area
      .width
      .saturating_sub(horizontal_padding(area.width) * 2)
  } else {
    let min_width = logo_width() as u16 + 2;
    popup::constrained_width(area.width)
      .saturating_sub(1)
      .max(min_width)
      .min(area.width)
  };
  input.set_width(box_width);
  let box_height = input.desired_box_height(area.height.saturating_sub(2));
  let [_top, messages, queued_messages, _gap, input_area, _bottom] = area
    .layout(&Layout::vertical([
      Constraint::Min(1),
      Constraint::Length(ORIENTATION_HEIGHT),
      Constraint::Length(0),
      Constraint::Length(ORIENTATION_GAP),
      Constraint::Length(box_height),
      Constraint::Min(1),
    ]));
  let width = box_width.min(input_area.width);
  let input = Rect::new(
    input_area.x + input_area.width.saturating_sub(width) / 2,
    input_area.y,
    width,
    input_area.height,
  );
  return ContentAreas {
    messages,
    queued_messages,
    input,
  };
}

fn logo_width() -> usize {
  return LOGO_LINES
    .iter()
    .map(|line| line.chars().count())
    .max()
    .unwrap_or_default();
}

pub fn draw(frame: &mut Frame, area: Rect) {
  let padding = horizontal_padding(area.width);
  let area = area.inner(Margin {
    horizontal: padding,
    vertical: 0,
  });
  let version = format!("v{}", env!("CARGO_PKG_VERSION"));
  let logo_width = logo_width();
  let logo_lines = LOGO_LINES.iter().map(|line| {
    let padding = " ".repeat(logo_width - line.chars().count());
    Line::from(Span::styled(
      format!("{line}{padding}"),
      Style::default().bold(),
    ))
  });
  let lines = logo_lines
    .chain([
      Line::from(""),
      Line::from(Span::styled(version, Style::default().fg(Color::DarkGray))),
    ])
    .collect::<Vec<_>>();
  frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area);
}
