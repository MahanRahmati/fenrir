use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{
  List, ListItem, ListState, Paragraph, Scrollbar, ScrollbarOrientation,
  ScrollbarState,
};

use crate::tui::icon::BORDER_VERTICAL;
use crate::tui::popup::{Popup, expanded_width};
use crate::tui::popup_search::PopupSearch;

const MAX_VISIBLE_ROWS: usize = 10;

pub struct PopupList {
  popup: Popup,
  search: PopupSearch,
  selected: usize,
  selected_index: Option<usize>,
  list_state: ListState,
}

impl PopupList {
  pub fn new() -> Self {
    return Self {
      popup: Popup::new(),
      search: PopupSearch::new(),
      selected: 0,
      selected_index: None,
      list_state: ListState::default(),
    };
  }

  pub fn draw<F>(
    &mut self,
    frame: &mut Frame,
    title: &str,
    item_width: usize,
    rows_per_item: u16,
    build_items: F,
  ) where
    F: FnOnce(usize, &[usize], usize) -> Vec<ListItem<'static>>,
  {
    let matches = self.search.matches();
    let item_count = matches.len();
    let area = frame.area();
    let total_rows = item_count * rows_per_item as usize;
    let visible_rows = total_rows.clamp(1, MAX_VISIBLE_ROWS);
    let has_scrollbar = total_rows > MAX_VISIBLE_ROWS;
    let scrollbar_width = u16::from(has_scrollbar) * 2;
    let popup_width =
      expanded_width(area.width, item_width + scrollbar_width as usize);
    let popup_height = visible_rows as u16 + 6;
    let popup_area = area.centered(
      Constraint::Length(popup_width),
      Constraint::Length(popup_height.min(area.height)),
    );

    let query = self.search.query();
    if let Some(list_area) =
      self
        .popup
        .draw_header(frame, title, Some(query), true, true, popup_area)
    {
      if item_count == 0 {
        frame.render_widget(
          Paragraph::new(" No matches")
            .style(Style::default().fg(Color::DarkGray)),
          list_area,
        );
        return;
      }

      let content_width = list_area.width.saturating_sub(scrollbar_width);
      let content_area =
        Rect::new(list_area.x, list_area.y, content_width, list_area.height);
      let items = build_items(content_width as usize, matches, self.selected);
      let list = List::new(items).highlight_style(Style::default().reversed());
      frame.render_stateful_widget(list, content_area, &mut self.list_state);

      if has_scrollbar {
        let mut scrollbar_state = ScrollbarState::new(total_rows)
          .position(self.selected.saturating_mul(rows_per_item as usize));
        frame.render_stateful_widget(
          Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some(BORDER_VERTICAL))
            .track_style(Style::new().fg(Color::DarkGray))
            .thumb_style(Style::new().fg(Color::Gray)),
          list_area,
          &mut scrollbar_state,
        );
      }
    }
  }

  pub fn handle_input(&mut self, key: KeyCode) -> bool {
    if !self.popup.is_open() {
      return false;
    }

    match key {
      KeyCode::Up => {
        if self.selected > 0 {
          self.selected -= 1;
          self.list_state.select(Some(self.selected));
        }
        return true;
      }
      KeyCode::Down => {
        if self.selected + 1 < self.search.matches().len() {
          self.selected += 1;
          self.list_state.select(Some(self.selected));
        }
        return true;
      }
      KeyCode::Enter => {
        self.selected_index = self.search.matches().get(self.selected).copied();
        self.close();
        return true;
      }
      KeyCode::Esc => {
        self.close();
        return true;
      }
      KeyCode::Backspace => {
        self.search.backspace();
        self.reset_selection();
        return true;
      }
      KeyCode::Char(character) => {
        self.search.insert_char(character);
        self.reset_selection();
        return true;
      }
      _ => {
        self.close();
        return true;
      }
    }
  }

  fn reset_selection(&mut self) {
    self.selected = 0;
    self.list_state.select(if self.search.matches().is_empty() {
      None
    } else {
      Some(0)
    });
    *self.list_state.offset_mut() = 0;
  }

  pub fn open(&mut self, searchable: Vec<String>, selected: Option<usize>) {
    self.search.reset(searchable);
    self.selected_index = None;
    self.reset_selection();
    if let Some(selected) = selected
      && let Some(position) = self
        .search
        .matches()
        .iter()
        .position(|index| *index == selected)
    {
      self.selected = position;
      self.list_state.select(Some(position));
    }
    self.popup.open_popup();
  }

  pub fn close(&mut self) {
    self.popup.close_popup();
  }

  pub fn take_selected(&mut self) -> Option<usize> {
    return self.selected_index.take();
  }

  pub fn is_open(&self) -> bool {
    return self.popup.is_open();
  }
}
