use ratatui::Frame;
use ratatui::layout::{Alignment, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

use crate::tui::icon::{
  BORDER_HORIZONTAL, BORDER_LEFT_JUNCTION, BORDER_RIGHT_JUNCTION,
};
use crate::tui::is_narrow;
use crate::tui::utils::truncation::display_width;

const BORDER_STYLE: Style = Style::new().fg(Color::Yellow);
const PADDING: u16 = 1;
const CHROME_WIDTH: usize = 4;

pub fn constrained_width(screen_width: u16) -> u16 {
  return screen_width.saturating_mul(50).saturating_div(100).min(80);
}

pub fn expanded_width(screen_width: u16, content_width: usize) -> u16 {
  if is_narrow(screen_width) {
    return screen_width;
  }
  let base_width = constrained_width(screen_width);
  let required_width = content_width
    .saturating_add(CHROME_WIDTH)
    .min(screen_width as usize);
  return (required_width as u16).max(base_width);
}

pub struct Popup {
  show_popup: bool,
}

impl Popup {
  pub fn new() -> Self {
    return Self { show_popup: false };
  }

  pub fn draw_header(
    &self,
    frame: &mut Frame,
    title: &str,
    search: Option<&str>,
    close_hint: bool,
    dim: bool,
    popup_area: Rect,
  ) -> Option<Rect> {
    if !self.show_popup {
      return None;
    }
    if dim {
      dim_outside(frame, popup_area);
    }
    frame.render_widget(Clear, popup_area);
    frame.render_widget(
      Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(BORDER_STYLE),
      popup_area,
    );
    let inner_x = popup_area.x + 1;
    let inner_width = popup_area.width.saturating_sub(2);
    let content_x = inner_x + PADDING;
    let content_width = inner_width.saturating_sub(PADDING * 2);
    let mut y = popup_area.y + 1;
    let close_width = display_width("Esc Close") as u16;
    let title_width = if close_hint {
      content_width.saturating_sub(close_width.saturating_add(2))
    } else {
      content_width
    };
    frame.render_widget(
      Paragraph::new(title),
      Rect::new(content_x, y, title_width, 1),
    );
    if close_hint {
      let hint = Line::from(vec![
        Span::styled("Esc", Style::default()),
        Span::raw(" "),
        Span::styled("Close", Style::default().fg(Color::DarkGray)),
      ]);
      frame.render_widget(
        Paragraph::new(hint).alignment(Alignment::Right),
        Rect::new(content_x, y, content_width, 1),
      );
    }
    y += 1;
    render_separator(frame, popup_area.x, y, popup_area.width);
    y += 1;
    if let Some(query) = search {
      let (text, style) = if query.is_empty() {
        (
          "Type to filter".to_string(),
          Style::default().fg(Color::DarkGray),
        )
      } else {
        (query.to_string(), Style::default())
      };
      frame.render_widget(
        Paragraph::new(Line::styled(text, style)),
        Rect::new(content_x, y, content_width, 1),
      );
      y += 1;
      render_separator(frame, popup_area.x, y, popup_area.width);
      y += 1;
    }
    let content_height =
      popup_area.bottom().saturating_sub(1).saturating_sub(y);
    return Some(Rect::new(content_x, y, content_width, content_height));
  }

  pub fn open_popup(&mut self) {
    self.show_popup = true;
  }

  pub fn close_popup(&mut self) {
    self.show_popup = false;
  }

  pub fn is_open(&self) -> bool {
    return self.show_popup;
  }
}

fn dim_outside(frame: &mut Frame, popup_area: Rect) {
  let area = frame.area();
  let buffer = frame.buffer_mut();
  for y in area.y..area.bottom() {
    for x in area.x..area.right() {
      if popup_area.contains(Position::new(x, y)) {
        continue;
      }
      let cell = &mut buffer[(x, y)];
      cell.fg = Color::DarkGray;
      cell.modifier.insert(Modifier::DIM);
    }
  }
}

fn render_separator(frame: &mut Frame, x: u16, y: u16, width: u16) {
  let separator = format!(
    "{BORDER_LEFT_JUNCTION}{}{BORDER_RIGHT_JUNCTION}",
    BORDER_HORIZONTAL.repeat(width.saturating_sub(2) as usize)
  );
  frame.render_widget(
    Paragraph::new(Line::from(Span::styled(separator, BORDER_STYLE))),
    Rect::new(x, y, width, 1),
  );
}
