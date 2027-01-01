use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
  Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::tui::icon::BORDER_VERTICAL;
use crate::tui::popup::{Popup, expanded_width};
use crate::tui::utils::truncation::{display_width, truncate_end};
use crate::tui::{is_narrow, statusline_height};
use fenrir_core::engine::protocol::CommandInfo;

pub struct HelpPopup {
  popup: Popup,
  commands: Vec<CommandInfo>,
  scroll_offset: usize,
  visible_items: usize,
}

impl HelpPopup {
  pub fn new() -> Self {
    return Self {
      popup: Popup::new(),
      commands: Vec::new(),
      scroll_offset: 0,
      visible_items: 0,
    };
  }

  pub fn draw(&mut self, frame: &mut Frame) {
    if !self.popup.is_open() {
      return;
    }

    let area = frame.area();
    let num_commands = self.commands.len();
    let narrow = is_narrow(area.width);
    let rows_per_item = if narrow { 2 } else { 1 };
    let available_height =
      area.height.saturating_sub(statusline_height(area.width));
    let max_rows = available_height.saturating_sub(4) as usize;
    let visible_items = num_commands.min(max_rows / rows_per_item);
    let content_rows = visible_items * rows_per_item;
    self.visible_items = visible_items;
    self.scroll_offset = self
      .scroll_offset
      .min(num_commands.saturating_sub(visible_items));
    let popup_height = content_rows as u16 + 4;
    let has_scrollbar = num_commands > visible_items;
    let scrollbar_width = u16::from(has_scrollbar) * 2;
    let content_width = self
      .commands
      .iter()
      .map(|cmd| display_width(&command_line(cmd)))
      .max()
      .unwrap_or(0)
      .max(display_width("Available Commands"));
    let popup_width =
      expanded_width(area.width, content_width + scrollbar_width as usize);
    let mut popup_area = area.centered(
      Constraint::Length(popup_width),
      Constraint::Length(popup_height.min(available_height)),
    );
    let max_y = area.y + available_height.saturating_sub(popup_area.height);
    popup_area.y = popup_area.y.min(max_y);
    if let Some(content_area) = self.popup.draw_header(
      frame,
      "Available Commands",
      None,
      true,
      true,
      popup_area,
    ) {
      let text_width = content_area.width.saturating_sub(scrollbar_width);
      let lines: Vec<Line> = if narrow {
        let mut lines = Vec::new();
        for cmd in self
          .commands
          .iter()
          .skip(self.scroll_offset)
          .take(visible_items)
        {
          lines.push(Line::from(truncate_end(&cmd.name, text_width as usize)));
          lines.push(Line::from(Span::styled(
            truncate_end(&cmd.description, text_width as usize),
            Style::default().fg(Color::DarkGray),
          )));
        }
        lines
      } else {
        self
          .commands
          .iter()
          .skip(self.scroll_offset)
          .take(visible_items)
          .map(|cmd| {
            Line::from(truncate_end(&command_line(cmd), text_width as usize))
          })
          .collect()
      };
      let paragraph = Paragraph::new(lines);
      let text_area = Rect::new(
        content_area.x,
        content_area.y,
        text_width,
        content_area.height,
      );
      frame.render_widget(paragraph, text_area);
      if has_scrollbar {
        let mut scrollbar_state =
          ScrollbarState::new(num_commands).position(self.scroll_offset);
        frame.render_stateful_widget(
          Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some(BORDER_VERTICAL))
            .track_style(Style::new().fg(Color::DarkGray))
            .thumb_style(Style::new().fg(Color::Gray)),
          content_area,
          &mut scrollbar_state,
        );
      }
    }
  }

  pub fn handle_input(&mut self, key: KeyCode) -> bool {
    if !self.popup.is_open() {
      return false;
    }

    let num_commands = self.commands.len();
    let visible_rows = self.visible_items;
    if num_commands <= visible_rows {
      self.close_help_popup();
      return true;
    }
    match key {
      KeyCode::Up => {
        if self.scroll_offset > 0 {
          self.scroll_offset -= 1;
        }
      }
      KeyCode::Down => {
        if self.scroll_offset + visible_rows < num_commands {
          self.scroll_offset += 1;
        }
      }
      _ => self.close_help_popup(),
    }
    return true;
  }

  pub fn open_help_popup(&mut self, commands: Vec<CommandInfo>) {
    self.commands = commands;
    self.scroll_offset = 0;
    self.popup.open_popup();
  }

  fn close_help_popup(&mut self) {
    self.popup.close_popup();
  }

  pub fn is_open(&self) -> bool {
    return self.popup.is_open();
  }
}

fn command_line(cmd: &CommandInfo) -> String {
  return format!("{} - {}", cmd.name, cmd.description);
}
