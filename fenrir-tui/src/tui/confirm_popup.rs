use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Rect};
use ratatui::widgets::{Paragraph, Wrap};

use crate::tui::button::Button;
use crate::tui::popup::{Popup, constrained_width};

const BUTTON_HEIGHT: u16 = 3;
const BUTTON_GAP: u16 = 4;
const POPUP_PADDING: u16 = 1;

pub struct ConfirmPopup {
  popup: Popup,
  message: String,
  selected: bool,
  confirmed: bool,
}

impl ConfirmPopup {
  pub fn new() -> Self {
    return Self {
      popup: Popup::new(),
      message: String::new(),
      selected: false,
      confirmed: false,
    };
  }

  pub fn draw(&self, frame: &mut Frame) {
    if !self.popup.is_open() {
      return;
    }

    let area = frame.area();
    let popup_width = constrained_width(area.width);
    let message_width = popup_width
      .saturating_sub(2)
      .saturating_sub(POPUP_PADDING * 2)
      .max(1);
    let message_height = Paragraph::new(self.message.as_str())
      .wrap(Wrap { trim: true })
      .line_count(message_width) as u16;
    let popup_height = message_height.saturating_add(8).min(area.height);
    let popup_area = area.centered(
      Constraint::Length(popup_width),
      Constraint::Length(popup_height),
    );

    if let Some(content_area) =
      self.popup.draw_header(frame, "Confirm", None, popup_area)
    {
      let message_area = Rect::new(
        content_area.x + POPUP_PADDING,
        content_area.y,
        message_width,
        content_area.height.saturating_sub(BUTTON_HEIGHT + 1),
      );
      frame.render_widget(
        Paragraph::new(self.message.as_str()).wrap(Wrap { trim: true }),
        message_area,
      );
      let confirm = Button::new("Confirm").selected(!self.selected);
      let cancel = Button::new("Cancel").selected(self.selected);
      let buttons_width = confirm.width() + BUTTON_GAP + cancel.width();
      let buttons_x =
        content_area.x + content_area.width.saturating_sub(buttons_width) / 2;
      let confirm_area = Rect::new(
        buttons_x,
        content_area.y + content_area.height.saturating_sub(BUTTON_HEIGHT),
        confirm.width(),
        BUTTON_HEIGHT,
      );
      let cancel_area = Rect::new(
        confirm_area.x + confirm_area.width + BUTTON_GAP,
        confirm_area.y,
        cancel.width(),
        BUTTON_HEIGHT,
      );
      frame.render_widget(confirm, confirm_area);
      frame.render_widget(cancel, cancel_area);
    }
  }

  pub fn handle_input(&mut self, key: KeyCode) -> bool {
    if !self.popup.is_open() {
      return false;
    }

    match key {
      KeyCode::Left | KeyCode::Right => {
        self.selected = !self.selected;
        return true;
      }
      KeyCode::Enter => {
        self.confirmed = !self.selected;
        self.popup.close_popup();
        return true;
      }
      KeyCode::Esc => {
        self.popup.close_popup();
        return true;
      }
      _ => {
        return true;
      }
    }
  }

  pub fn open_confirm_popup(&mut self, message: String) {
    self.message = message;
    self.selected = false;
    self.confirmed = false;
    self.popup.open_popup();
  }

  pub fn get_confirmation(&mut self) -> bool {
    let confirmed = self.confirmed;
    self.confirmed = false;
    return confirmed;
  }

  pub fn close(&mut self) {
    self.popup.close_popup();
  }

  pub fn is_open(&self) -> bool {
    return self.popup.is_open();
  }
}
