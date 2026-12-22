use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Widget};

const PADDING: u16 = 1;

pub struct Button<'a> {
  label: &'a str,
  selected: bool,
}

impl<'a> Button<'a> {
  pub fn new(label: &'a str) -> Self {
    return Self {
      label,
      selected: false,
    };
  }

  pub fn selected(mut self, selected: bool) -> Self {
    self.selected = selected;
    return self;
  }

  pub fn width(&self) -> u16 {
    return self.label.chars().count() as u16 + PADDING * 2 + 2;
  }
}

impl Widget for Button<'_> {
  fn render(self, area: Rect, buf: &mut Buffer) {
    let (border_style, label_style) = if self.selected {
      (
        Style::default().fg(Color::Yellow),
        Style::default()
          .fg(Color::Yellow)
          .add_modifier(Modifier::BOLD),
      )
    } else {
      (
        Style::default().fg(Color::DarkGray),
        Style::default().fg(Color::Gray),
      )
    };
    let block = Block::default()
      .borders(Borders::ALL)
      .border_type(BorderType::Rounded)
      .border_style(border_style);
    Paragraph::new(Span::styled(self.label, label_style))
      .alignment(Alignment::Center)
      .block(block)
      .render(area, buf);
  }
}
