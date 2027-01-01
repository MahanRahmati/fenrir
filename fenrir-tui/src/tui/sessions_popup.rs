use std::cmp::Reverse;
use std::time::{SystemTime, UNIX_EPOCH};

use ratatui::Frame;
use ratatui::crossterm::event::{
  KeyCode, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
  List, ListItem, ListState, Paragraph, Scrollbar, ScrollbarOrientation,
  ScrollbarState,
};
use uuid::Uuid;

use crate::tui::icon::{BORDER_VERTICAL, STATUS_ICON};
use crate::tui::is_narrow;
use crate::tui::popup::Popup;
use crate::tui::popup_search::PopupSearch;
use crate::tui::spinner::Spinner;
use crate::tui::statusline_height;
use crate::tui::utils::truncation::{display_width, truncate_end};
use fenrir_core::engine::protocol::{SessionStatus, SessionSummary};
use fenrir_core::utils::datetime::{
  format_compact_timestamp, format_compact_timestamp_at,
};

const WIDTH: u16 = 40;
const DETAIL_GAP: usize = 2;

pub struct SessionsPopup {
  popup: Popup,
  search: PopupSearch,
  sessions: Vec<SessionSummary>,
  current: Option<Uuid>,
  selected: usize,
  selected_result: Option<Uuid>,
  list_state: ListState,
  now: Option<i64>,
  spinner: Spinner,
  popup_area: Rect,
  list_area: Rect,
  rows_per_item: usize,
}

impl SessionsPopup {
  pub fn new() -> Self {
    return Self {
      popup: Popup::new(),
      search: PopupSearch::new(),
      sessions: Vec::new(),
      current: None,
      selected: 0,
      selected_result: None,
      list_state: ListState::default(),
      now: None,
      spinner: Spinner::new(),
      popup_area: Rect::default(),
      list_area: Rect::default(),
      rows_per_item: 1,
    };
  }

  pub fn is_open(&self) -> bool {
    return self.popup.is_open();
  }

  pub fn is_animating(&self) -> bool {
    return self.is_open()
      && self
        .sessions
        .iter()
        .any(|session| session.status == SessionStatus::Working);
  }

  pub fn set_now(&mut self, timestamp: i64) {
    self.now = Some(timestamp);
  }

  pub fn toggle(&mut self) {
    if self.popup.is_open() {
      self.close();
      return;
    }
    self.selected_result = None;
    self.search.reset(self.searchable());
    self.reset_selection();
    self.select_current();
    self.popup.open_popup();
  }

  pub fn open(&mut self, sessions: Vec<SessionSummary>, current: Option<Uuid>) {
    self.sessions = sessions;
    self.current = current;
    self.sort();
    self.selected_result = None;
    self.search.reset(self.searchable());
    self.reset_selection();
    self.select_current();
    self.popup.open_popup();
  }

  pub fn close(&mut self) {
    self.popup.close_popup();
  }

  pub fn take_selected(&mut self) -> Option<Uuid> {
    return self.selected_result.take();
  }

  pub fn update_sessions(&mut self, sessions: Vec<SessionSummary>) {
    let selected_id = self.selected_session_id();
    self.sessions = sessions;
    self.sort();
    self.sync_search(selected_id);
  }

  pub fn update_session_status(
    &mut self,
    session_id: Uuid,
    status: SessionStatus,
  ) {
    let Some(session) = self
      .sessions
      .iter_mut()
      .find(|session| session.id == session_id)
    else {
      return;
    };
    session.status = status;
  }

  pub fn sync_session(&mut self, summary: SessionSummary) {
    let id = summary.id;
    self.upsert(summary);
    self.current = Some(id);
    self.sort();
    self.sync_search(Some(id));
  }

  pub fn update_title(&mut self, session_id: Uuid, title: String) {
    let selected_id = self.selected_session_id();
    let Some(session) = self
      .sessions
      .iter_mut()
      .find(|session| session.id == session_id)
    else {
      return;
    };
    session.title = Some(title);
    self.sync_search(selected_id);
  }

  pub fn touch_session(&mut self, session_id: Uuid) {
    let selected_id = self.selected_session_id();
    let Ok(elapsed) = SystemTime::now().duration_since(UNIX_EPOCH) else {
      return;
    };
    let Some(session) = self
      .sessions
      .iter_mut()
      .find(|session| session.id == session_id)
    else {
      return;
    };
    session.last_interaction = elapsed.as_secs() as i64;
    self.sort();
    self.sync_search(selected_id);
  }

  pub fn handle_input(&mut self, key: KeyCode) -> bool {
    if !self.popup.is_open() {
      return false;
    }

    match key {
      KeyCode::Up => {
        self.move_selected(-1);
        return true;
      }
      KeyCode::Down => {
        self.move_selected(1);
        return true;
      }
      KeyCode::PageUp => {
        let page = self.page_size() as isize;
        self.move_selected(-page);
        return true;
      }
      KeyCode::PageDown => {
        let page = self.page_size() as isize;
        self.move_selected(page);
        return true;
      }
      KeyCode::Home => {
        self.set_selected(0);
        return true;
      }
      KeyCode::End => {
        let last = self.search.matches().len().saturating_sub(1);
        self.set_selected(last);
        return true;
      }
      KeyCode::Enter => {
        self.selected_result = self.selected_session_id();
        self.close();
        return true;
      }
      KeyCode::Esc => {
        self.close();
        return true;
      }
      KeyCode::Backspace => {
        let selected_id = self.selected_session_id();
        self.search.backspace();
        self.restore_selection(selected_id);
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

  pub fn handle_mouse(&mut self, mouse: &MouseEvent) {
    if !self.popup.is_open() {
      return;
    }
    let position = Position::new(mouse.column, mouse.row);
    match mouse.kind {
      MouseEventKind::ScrollUp if self.popup_area.contains(position) => {
        self.move_selected(-1);
      }
      MouseEventKind::ScrollDown if self.popup_area.contains(position) => {
        self.move_selected(1);
      }
      MouseEventKind::Down(MouseButton::Left)
        if self.list_area.contains(position) =>
      {
        let row_offset = mouse.row.saturating_sub(self.list_area.y) as usize
          / self.rows_per_item.max(1);
        let row = self.list_state.offset() + row_offset;
        let Some(index) = self.search.matches().get(row) else {
          return;
        };
        self.selected_result =
          self.sessions.get(*index).map(|session| session.id);
        self.close();
      }
      _ => {}
    }
  }

  pub fn draw(&mut self, frame: &mut Frame) {
    let area = frame.area();
    let item_count = self.search.matches().len();
    let popup_width = WIDTH.min(area.width);
    let popup_height =
      area.height.saturating_sub(statusline_height(area.width));
    let popup_area = Rect::new(area.x, area.y, popup_width, popup_height);
    let query = self.search.query();
    let Some(list_area) = self.popup.draw_header(
      frame,
      "Sessions",
      Some(query),
      true,
      true,
      popup_area,
    ) else {
      return;
    };
    self.popup_area = popup_area;
    let narrow = is_narrow(area.width);
    let rows_per_item = if narrow { 2 } else { 1 };
    self.rows_per_item = rows_per_item;
    if item_count == 0 {
      self.list_area = list_area;
      self.list_state.select(None);
      frame.render_widget(
        Paragraph::new(" No matches")
          .style(Style::default().fg(Color::DarkGray)),
        list_area,
      );
      return;
    }

    let total_rows = item_count * rows_per_item;
    let has_scrollbar = total_rows > list_area.height as usize;
    let scrollbar_width = u16::from(has_scrollbar) * 2;
    let content_width = list_area.width.saturating_sub(scrollbar_width);
    let content_area =
      Rect::new(list_area.x, list_area.y, content_width, list_area.height);
    self.list_area = content_area;
    let width = content_width as usize;
    let current = self.current;
    let working_icon = self.spinner.frame().to_string();
    let status_width = display_width(&working_icon);
    let prefix_width = status_width.saturating_add(1);
    let status_padding = " ".repeat(prefix_width);
    let now = self.now;
    let selected = self.selected;
    let matches = self.search.matches().to_vec();
    let items: Vec<ListItem> = matches
      .iter()
      .enumerate()
      .map(|(position, index)| {
        let session = &self.sessions[*index];
        let is_current = current == Some(session.id);
        let is_selected = position == selected;
        let title_style = if is_current && !is_selected {
          Style::default().fg(Color::Yellow)
        } else {
          Style::default()
        };
        let (indicator, indicator_style) = match session.status {
          SessionStatus::Idle => (" ", Style::default()),
          SessionStatus::Working => {
            (working_icon.as_str(), Style::default().fg(Color::Cyan))
          }
          SessionStatus::AwaitingApproval => {
            (STATUS_ICON, Style::default().fg(Color::Yellow))
          }
          SessionStatus::Completed => {
            (STATUS_ICON, Style::default().fg(Color::Green))
          }
        };
        let indicator_style = if is_selected {
          Style::default()
        } else {
          indicator_style
        };
        let indicator_width = display_width(indicator);
        let indicator_padding =
          " ".repeat(prefix_width.saturating_sub(indicator_width));
        let formatted = match now {
          Some(now) => {
            format_compact_timestamp_at(session.last_interaction, now)
          }
          None => format_compact_timestamp(session.last_interaction),
        };
        let timestamp_width = display_width(&formatted);
        let timestamp_style = if is_selected {
          Style::default()
        } else {
          Style::default().fg(Color::DarkGray)
        };
        if narrow {
          let title = truncate_end(
            session.title.as_deref().unwrap_or("Untitled Session"),
            width.saturating_sub(prefix_width),
          );
          let timestamp = format!("{status_padding}{formatted}");
          return ListItem::new(vec![
            Line::from(vec![
              Span::styled(indicator, indicator_style),
              Span::raw(indicator_padding),
              Span::styled(title, title_style),
            ]),
            Line::from(Span::styled(timestamp, timestamp_style)),
          ]);
        }
        let title_width = width
          .saturating_sub(prefix_width)
          .saturating_sub(DETAIL_GAP)
          .saturating_sub(timestamp_width);
        let title = truncate_end(
          session.title.as_deref().unwrap_or("Untitled Session"),
          title_width,
        );
        let spacer = width
          .saturating_sub(prefix_width)
          .saturating_sub(display_width(&title))
          .saturating_sub(timestamp_width);
        return ListItem::new(Line::from(vec![
          Span::styled(indicator, indicator_style),
          Span::raw(indicator_padding),
          Span::styled(title, title_style),
          Span::raw(" ".repeat(spacer)),
          Span::styled(formatted, timestamp_style),
        ]));
      })
      .collect();

    let list = List::new(items).highlight_style(Style::default().reversed());
    frame.render_stateful_widget(list, content_area, &mut self.list_state);

    if has_scrollbar {
      let mut scrollbar_state = ScrollbarState::new(total_rows)
        .position(self.selected.saturating_mul(rows_per_item));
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

  fn searchable(&self) -> Vec<String> {
    return self
      .sessions
      .iter()
      .map(|session| {
        session
          .title
          .clone()
          .unwrap_or_else(|| "Untitled Session".to_string())
      })
      .collect();
  }

  fn sort(&mut self) {
    self
      .sessions
      .sort_by_key(|session| Reverse(session.last_interaction));
  }

  fn upsert(&mut self, summary: SessionSummary) {
    match self
      .sessions
      .iter_mut()
      .find(|session| session.id == summary.id)
    {
      Some(session) => *session = summary,
      None => self.sessions.push(summary),
    }
  }

  fn sync_search(&mut self, selected_id: Option<Uuid>) {
    let searchable = self.searchable();
    self.search.update_searchable(searchable);
    self.restore_selection(selected_id);
  }

  fn select_current(&mut self) {
    let Some(current) = self.current else {
      return;
    };
    let Some(index) = self.position_of(current) else {
      return;
    };
    let Some(position) = self
      .search
      .matches()
      .iter()
      .position(|matched| *matched == index)
    else {
      return;
    };
    self.set_selected(position);
  }

  fn position_of(&self, id: Uuid) -> Option<usize> {
    return self.sessions.iter().position(|session| session.id == id);
  }

  fn selected_session_id(&self) -> Option<Uuid> {
    let index = *self.search.matches().get(self.selected)?;
    return self.sessions.get(index).map(|session| session.id);
  }

  fn restore_selection(&mut self, id: Option<Uuid>) {
    let position = id.and_then(|id| self.position_of(id)).and_then(|index| {
      self
        .search
        .matches()
        .iter()
        .position(|matched| *matched == index)
    });
    match position {
      Some(position) => self.set_selected(position),
      None => self.reset_selection(),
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

  fn set_selected(&mut self, position: usize) {
    let count = self.search.matches().len();
    if count == 0 {
      self.selected = 0;
      self.list_state.select(None);
      return;
    }
    self.selected = position.min(count - 1);
    self.list_state.select(Some(self.selected));
  }

  fn move_selected(&mut self, delta: isize) {
    let count = self.search.matches().len();
    if count == 0 {
      return;
    }
    let position = if delta < 0 {
      self.selected.saturating_sub(delta.unsigned_abs())
    } else {
      self.selected.saturating_add(delta as usize).min(count - 1)
    };
    self.set_selected(position);
  }

  fn page_size(&self) -> usize {
    return (self.list_area.height as usize / self.rows_per_item.max(1)).max(1);
  }
}
