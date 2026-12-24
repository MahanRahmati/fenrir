use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::ListItem;

use crate::tui::is_narrow;
use crate::tui::popup_list::PopupList;
use crate::tui::utils::truncation::{display_width, truncate_end};
use fenrir_core::engine::protocol::PersonaInfo;
use fenrir_core::provider_manager::Model;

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
    return self.description.clone();
  }

  fn popup_search(&self) -> String {
    return format!("{} {}", self.name, self.description);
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
    let narrow = is_narrow(frame.area().width);
    let rows_per_item = if narrow { 2 } else { 1 };
    let item_width = items
      .iter()
      .enumerate()
      .map(|(index, item)| {
        let marker = if current == Some(index) { "●" } else { " " };
        let prefix = format!("{marker} ");
        return display_width(&prefix)
          .saturating_add(display_width(&item.popup_label()))
          .saturating_add(DETAIL_GAP)
          .saturating_add(display_width(&item.popup_detail()));
      })
      .max()
      .unwrap_or(0);
    self.list.draw(
      frame,
      title,
      item_width,
      rows_per_item,
      |popup_width, indices, selected| {
        indices
          .iter()
          .enumerate()
          .map(|(position, &index)| {
            let item = &items[index];
            let marker = if current == Some(index) { "●" } else { " " };
            let prefix = format!("{marker} ");
            let prefix_width = display_width(&prefix);
            let detail = item.popup_detail();
            if narrow {
              let label_text = truncate_end(
                &item.popup_label(),
                popup_width.saturating_sub(prefix_width),
              );
              let label_line =
                Line::from(Span::raw(format!("{prefix}{label_text}")));
              let detail_text =
                truncate_end(&detail, popup_width.saturating_sub(prefix_width));
              let detail_style = if position == selected {
                Style::default()
              } else {
                Style::default().fg(Color::DarkGray)
              };
              let detail_line = Line::from(Span::styled(
                format!("{}{detail_text}", " ".repeat(prefix_width)),
                detail_style,
              ));
              return ListItem::new(vec![label_line, detail_line]);
            }
            let detail_width = Span::raw(detail.as_str()).width();
            let max_label_width = popup_width
              .saturating_sub(detail_width)
              .saturating_sub(DETAIL_GAP);
            let label_text = truncate_end(
              &item.popup_label(),
              max_label_width.saturating_sub(prefix_width),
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
      },
    );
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
