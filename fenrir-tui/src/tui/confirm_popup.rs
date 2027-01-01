use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::widgets::{Paragraph, Wrap};

use crate::tui::button::Button;
use crate::tui::popup::Popup;
use crate::tui::{horizontal_padding, statusline_height};

const BUTTON_HEIGHT: u16 = 3;
const BUTTON_GAP: u16 = 4;

pub struct ConfirmPopup {
  popup: Popup,
  message: String,
  cancel_selected: bool,
  confirmed: bool,
}

impl ConfirmPopup {
  pub fn new() -> Self {
    return Self {
      popup: Popup::new(),
      message: String::new(),
      cancel_selected: true,
      confirmed: false,
    };
  }

  pub fn draw(&self, frame: &mut Frame) {
    if !self.popup.is_open() {
      return;
    }

    let area = frame.area();
    let padding = horizontal_padding(area.width);
    let popup_width = area.width.saturating_sub(padding * 2).max(1);
    let message_width = popup_width.saturating_sub(4).max(1);
    let message_height = Paragraph::new(self.message.as_str())
      .wrap(Wrap { trim: true })
      .line_count(message_width) as u16;
    let available_height =
      area.height.saturating_sub(statusline_height(area.width));
    let popup_height = message_height.saturating_add(8).min(available_height);
    let popup_x = area.x + area.width.saturating_sub(popup_width) / 2;
    let popup_y = area.y + available_height.saturating_sub(popup_height);
    let popup_area = Rect::new(popup_x, popup_y, popup_width, popup_height);

    if let Some(content_area) = self
      .popup
      .draw_header(frame, "Confirm", None, false, true, popup_area)
    {
      let message_area = Rect::new(
        content_area.x,
        content_area.y,
        content_area.width.max(1),
        content_area.height.saturating_sub(BUTTON_HEIGHT + 1),
      );
      frame.render_widget(
        Paragraph::new(self.message.as_str()).wrap(Wrap { trim: true }),
        message_area,
      );
      let confirm = Button::new("Confirm").selected(!self.cancel_selected);
      let cancel = Button::new("Cancel").selected(self.cancel_selected);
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
        self.cancel_selected = !self.cancel_selected;
        return true;
      }
      KeyCode::Enter => {
        self.confirmed = !self.cancel_selected;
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
    self.cancel_selected = true;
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
