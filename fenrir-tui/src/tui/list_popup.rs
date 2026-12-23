use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::ListItem;

use crate::tui::popup_list::PopupList;
use fenrir_core::engine::protocol::{PersonaInfo, SessionSummary};
use fenrir_core::provider_manager::Model;
use fenrir_core::utils::datetime::format_timestamp;

const DETAIL_GAP: usize = 2;

pub trait PopupItem {
  fn popup_label(&self) -> String;
  fn popup_detail(&self) -> String;
  fn popup_search(&self) -> String;
}

impl PopupItem for Model {
  fn popup_label(&self) -> String {
    return self.label();
  }

  fn popup_detail(&self) -> String {
    return self.provider.to_string();
  }

  fn popup_search(&self) -> String {
    return format!("{} {}", self.label(), self.provider);
  }
}

impl PopupItem for PersonaInfo {
  fn popup_label(&self) -> String {
    return self.name.clone();
  }

  fn popup_detail(&self) -> String {
    return format!("- {}", self.description);
  }

  fn popup_search(&self) -> String {
    return format!("{} {}", self.name, self.description);
  }
}

impl PopupItem for SessionSummary {
  fn popup_label(&self) -> String {
    return self
      .title
      .as_deref()
      .unwrap_or("Untitled Session")
      .to_string();
  }

  fn popup_detail(&self) -> String {
    return format_timestamp(self.last_interaction);
  }

  fn popup_search(&self) -> String {
    return self.popup_label();
  }
}

pub struct ListPopup<T> {
  list: PopupList,
  items: Vec<T>,
  current: Option<usize>,
}

impl<T: PopupItem> ListPopup<T> {
  pub fn new() -> Self {
    return Self {
      list: PopupList::new(),
      items: Vec::new(),
      current: None,
    };
  }

  pub fn draw(&mut self, frame: &mut Frame, title: &str) {
    let items = &self.items;
    let current = self.current;
    self.list.draw(frame, title, |popup_width, indices| {
      indices
        .iter()
        .map(|&index| {
          let item = &items[index];
          let marker = if current == Some(index) { "●" } else { " " };
          let prefix = format!("{marker} ");
          let detail = item.popup_detail();
          let detail_width = Span::raw(detail.as_str()).width();
          let max_label_width = popup_width
            .saturating_sub(detail_width)
            .saturating_sub(DETAIL_GAP);
          let label_text = truncate_to_width(
            &item.popup_label(),
            max_label_width.saturating_sub(Span::raw(prefix.as_str()).width()),
          );
          let label = format!("{prefix}{label_text}");
          let label_width = Span::raw(label.as_str()).width();
          let spacer_width = popup_width
            .saturating_sub(label_width.saturating_add(detail_width));
          let spacer = " ".repeat(spacer_width);
          return ListItem::new(Line::from(vec![
            Span::raw(label),
            Span::raw(spacer),
            Span::raw(detail),
          ]));
        })
        .collect()
    });
  }

  pub fn handle_input(&mut self, key: KeyCode) -> bool {
    return self.list.handle_input(key);
  }

  pub fn open(&mut self, items: Vec<T>, current: Option<usize>) {
    let searchable = items.iter().map(PopupItem::popup_search).collect();
    self.items = items;
    self.current = current;
    self.list.open(searchable, current);
  }

  pub fn take_selected_index(&mut self) -> Option<usize> {
    return self.list.take_selected();
  }

  pub fn item(&self, index: usize) -> Option<&T> {
    return self.items.get(index);
  }

  pub fn is_open(&self) -> bool {
    return self.list.is_open();
  }
}

fn truncate_to_width(text: &str, max_width: usize) -> String {
  let span = Span::raw(text);
  if span.width() <= max_width {
    return text.to_string();
  }
  if max_width == 0 {
    return String::new();
  }
  if max_width == 1 {
    return "…".to_string();
  }
  let mut result = String::new();
  let mut width = 0;
  for grapheme in span.styled_graphemes(Style::default()) {
    let grapheme_width = Span::raw(grapheme.symbol).width();
    if width + grapheme_width > max_width - 1 {
      break;
    }
    result.push_str(grapheme.symbol);
    width += grapheme_width;
  }
  result.push('…');
  return result;
}
