mod empty;
mod session;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};

use crate::tui::input::Input;
use crate::tui::queued_messages_list::QueueMessagesList;
use crate::tui::statusline_height;

pub struct Areas {
  pub messages: Rect,
  pub queued_messages: Rect,
  pub input: Rect,
  pub status_bar: Rect,
}

pub struct ContentAreas {
  pub messages: Rect,
  pub queued_messages: Rect,
  pub input: Rect,
}

pub fn draw_empty(frame: &mut Frame, area: Rect) {
  empty::draw(frame, area);
}

pub fn layout(
  area: Rect,
  input: &mut Input,
  queued_messages: &QueueMessagesList,
  has_messages: bool,
  has_queued_messages: bool,
) -> Areas {
  let status_height = statusline_height(area.width);
  let [body_area, status_bar] = area.layout(&Layout::vertical([
    Constraint::Min(1),
    Constraint::Length(status_height),
  ]));
  let content = if has_messages {
    session::layout(body_area, input, queued_messages, has_queued_messages)
  } else {
    empty::layout(body_area, input)
  };
  return Areas {
    messages: content.messages,
    queued_messages: content.queued_messages,
    input: content.input,
    status_bar,
  };
}
