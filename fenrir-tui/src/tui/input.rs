use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

use crate::tui::container::{Container, Footer};

pub const MAX_INPUT_HEIGHT: u16 = 8;
const PLACEHOLDER: &str = "Type a message, or / for commands";

struct Row {
  start: usize,
  text: String,
  width: usize,
}

impl Row {
  fn new(start: usize) -> Self {
    return Self {
      start,
      text: String::new(),
      width: 0,
    };
  }
}

fn display_width(character: char) -> usize {
  return UnicodeWidthChar::width(character).unwrap_or(0);
}

fn text_width(text: &str) -> usize {
  return text.chars().map(display_width).sum();
}

fn split_tail(row: &mut Row, break_at: usize) -> Row {
  let byte_index = row
    .text
    .char_indices()
    .nth(break_at)
    .map(|(index, _)| index)
    .unwrap_or(row.text.len());
  let tail_text = row.text.split_off(byte_index);
  let head_width = text_width(&row.text);
  let tail_width = row.width.saturating_sub(head_width);
  row.width = head_width;
  return Row {
    start: row.start + break_at,
    text: tail_text,
    width: tail_width,
  };
}

fn layout_rows(text: &str, width: usize) -> Vec<Row> {
  let max_width = width.max(1);
  let mut rows = Vec::new();
  let mut row = Row::new(0);
  let mut last_break: Option<usize> = None;
  let mut index = 0;
  for character in text.chars() {
    if character == '\n' {
      rows.push(row);
      index += 1;
      row = Row::new(index);
      last_break = None;
      continue;
    }
    let character_width = display_width(character);
    loop {
      if row.width + character_width <= max_width || row.text.is_empty() {
        row.text.push(character);
        row.width += character_width;
        if character.is_whitespace() {
          last_break = Some(row.text.chars().count());
        }
        break;
      }
      if let Some(break_at) = last_break.take() {
        let tail = split_tail(&mut row, break_at);
        rows.push(row);
        row = tail;
        continue;
      }
      rows.push(row);
      row = Row::new(index);
    }
    index += 1;
  }
  rows.push(row);
  return rows;
}

fn cursor_offset(row: &Row, column: usize) -> usize {
  let mut width = 0;
  let mut offset = 0;
  for character in row.text.chars() {
    let next = width + display_width(character);
    if next > column {
      break;
    }
    width = next;
    offset += 1;
  }
  return offset;
}

pub struct Input {
  pub content: String,
  pub character_index: usize,
  pub width: usize,
  pub scroll_offset: usize,
  persona_name: String,
  model_name: String,
  image_model_name: String,
  tts_model_name: String,
  suggestion: Option<String>,
}

impl Input {
  pub fn new() -> Self {
    return Self {
      content: String::new(),
      character_index: 0,
      width: 1,
      scroll_offset: 0,
      persona_name: String::new(),
      model_name: String::new(),
      image_model_name: String::new(),
      tts_model_name: String::new(),
      suggestion: None,
    };
  }

  pub fn set_persona(&mut self, name: &str) {
    self.persona_name = name.to_string();
  }

  pub fn set_model(&mut self, name: &str) {
    self.model_name = name.to_string();
  }

  pub fn set_image_model(&mut self, name: &str) {
    self.image_model_name = name.to_string();
  }

  pub fn set_tts_model(&mut self, name: &str) {
    self.tts_model_name = name.to_string();
  }

  pub fn set_suggestion(&mut self, suggestion: String) {
    if self.content.is_empty() && !suggestion.trim().is_empty() {
      self.suggestion = Some(suggestion);
    }
  }

  pub fn clear_suggestion(&mut self) {
    self.suggestion = None;
  }

  pub fn has_suggestion(&self) -> bool {
    return self.suggestion.is_some();
  }

  pub fn accept_suggestion(&mut self) -> bool {
    let Some(suggestion) = self.suggestion.take() else {
      return false;
    };
    self.content = suggestion;
    self.character_index = self.content.chars().count();
    self.scroll_offset = 0;
    return true;
  }

  pub fn set_content(&mut self, content: String) {
    self.suggestion = None;
    self.content = content;
    self.character_index = self.content.chars().count();
    self.scroll_offset = 0;
  }

  pub fn at_start(&self) -> bool {
    return self.character_index == 0;
  }

  pub fn at_end(&self) -> bool {
    return self.character_index >= self.content.chars().count();
  }

  pub fn move_cursor_left(&mut self) {
    let cursor_moved_left = self.character_index.saturating_sub(1);
    self.character_index = self.clamp_cursor(cursor_moved_left);
  }

  pub fn move_cursor_right(&mut self) {
    let cursor_moved_right = self.character_index.saturating_add(1);
    self.character_index = self.clamp_cursor(cursor_moved_right);
  }

  pub fn move_cursor_up(&mut self) {
    let (row_index, column) = self.cursor_position();
    if row_index == 0 {
      self.character_index = 0;
      return;
    }
    let rows = layout_rows(&self.content, self.width);
    let target = &rows[row_index - 1];
    let offset = cursor_offset(target, column);
    self.character_index = self.clamp_cursor(target.start + offset);
  }

  pub fn move_cursor_down(&mut self) {
    let (row_index, column) = self.cursor_position();
    let rows = layout_rows(&self.content, self.width);
    if row_index + 1 >= rows.len() {
      self.character_index = self.content.chars().count();
      return;
    }
    let target = &rows[row_index + 1];
    let offset = cursor_offset(target, column);
    self.character_index = self.clamp_cursor(target.start + offset);
  }

  pub fn enter_char(&mut self, new_char: char) {
    self.suggestion = None;
    let index = self.byte_index();
    self.content.insert(index, new_char);
    self.move_cursor_right();
  }

  fn byte_index(&self) -> usize {
    return self
      .content
      .char_indices()
      .map(|(i, _)| i)
      .nth(self.character_index)
      .unwrap_or(self.content.len());
  }

  pub fn delete_char(&mut self) {
    self.suggestion = None;
    let is_not_cursor_leftmost = self.character_index != 0;
    if is_not_cursor_leftmost {
      let current_index = self.character_index;
      let from_left_to_current_index = current_index - 1;
      let before_char_to_delete =
        self.content.chars().take(from_left_to_current_index);
      let after_char_to_delete = self.content.chars().skip(current_index);
      self.content =
        before_char_to_delete.chain(after_char_to_delete).collect();
      self.move_cursor_left();
    }
  }

  fn clamp_cursor(&self, new_cursor_pos: usize) -> usize {
    return new_cursor_pos.clamp(0, self.content.chars().count());
  }

  fn display_content(&self) -> &str {
    if self.content.is_empty() {
      return self.suggestion.as_deref().unwrap_or("");
    }
    return &self.content;
  }

  pub fn wrapped_line_count(&self) -> usize {
    return layout_rows(self.display_content(), self.width).len();
  }

  pub fn wrapped_lines(&self) -> Vec<String> {
    return layout_rows(self.display_content(), self.width)
      .into_iter()
      .map(|row| row.text)
      .collect();
  }

  pub fn cursor_position(&self) -> (usize, usize) {
    let rows = layout_rows(&self.content, self.width);
    let mut row_index = 0;
    for (index, row) in rows.iter().enumerate() {
      if row.start <= self.character_index {
        row_index = index;
      } else {
        break;
      }
    }
    let row = &rows[row_index];
    let offset = self.character_index.saturating_sub(row.start);
    let col: usize = row.text.chars().take(offset).map(display_width).sum();
    return (row_index, col);
  }

  pub fn update_scroll(&mut self, visible_lines: usize) {
    if visible_lines == 0 {
      return;
    }
    let (cursor_row, _) = self.cursor_position();
    if cursor_row < self.scroll_offset {
      self.scroll_offset = cursor_row;
    } else if cursor_row >= self.scroll_offset + visible_lines {
      self.scroll_offset = cursor_row - visible_lines + 1;
    }
  }

  pub fn set_width(&mut self, box_width: u16) {
    self.width = (box_width.saturating_sub(4) as usize).max(1);
  }

  fn footer_lines(&self) -> Vec<String> {
    let inner_width = self.width.saturating_add(2);
    let mut lines = vec![format!(" {}", self.persona_name)];
    for name in [
      &self.model_name,
      &self.image_model_name,
      &self.tts_model_name,
    ] {
      if name.is_empty() {
        continue;
      }
      let combined = format!("{} · {name}", lines.last().unwrap());
      if text_width(&combined) <= inner_width {
        *lines.last_mut().unwrap() = combined;
      } else {
        lines.push(format!(" {name}"));
      }
    }
    return lines;
  }

  fn overhead(&self) -> u16 {
    return 3 + self.footer_lines().len() as u16;
  }

  pub fn desired_box_height(&self, max_height: u16) -> u16 {
    let overhead = self.overhead();
    let wrapped = self.wrapped_line_count();
    let visible =
      wrapped.min(MAX_INPUT_HEIGHT.saturating_sub(overhead) as usize);
    return (overhead + visible as u16).min(max_height).max(overhead);
  }

  pub fn update_scroll_for_height(&mut self, area_height: u16) {
    let visible = area_height.saturating_sub(self.overhead()) as usize;
    self.update_scroll(visible);
  }

  pub fn widget(
    &self,
    area_height: u16,
    show_placeholder: bool,
  ) -> Container<'static> {
    let visible = area_height.saturating_sub(self.overhead()) as usize;
    let wrapped = self.wrapped_lines();
    let start = self.scroll_offset;
    let end = (start + visible).min(wrapped.len());
    let suggestion_style = Style::default().fg(Color::DarkGray);
    let placeholder_style = Style::default().fg(Color::DarkGray);
    let is_suggestion = self.content.is_empty() && self.suggestion.is_some();
    let is_placeholder =
      show_placeholder && self.content.is_empty() && !is_suggestion;
    let lines: Vec<Line> = wrapped[start..end]
      .iter()
      .map(|line| {
        if is_placeholder {
          return Line::from(Span::styled(
            format!(" {PLACEHOLDER}"),
            placeholder_style,
          ));
        }
        let text = format!(" {line}");
        if is_suggestion {
          Line::from(Span::styled(text, suggestion_style))
        } else {
          Line::from(text)
        }
      })
      .collect();
    let text = self.footer_lines().join("\n");
    let style = Style::default().fg(Color::Yellow).bold();
    let footer = Footer::new(text, Some(style));
    return Container::builder(lines)
      .color(Color::Gray)
      .footer(footer)
      .trim(false)
      .build();
  }

  const fn reset_cursor(&mut self) {
    self.character_index = 0;
  }

  pub fn submit_content(&mut self) -> String {
    self.suggestion = None;
    let mut value = std::mem::take(&mut self.content);
    while value.ends_with('\n') {
      value.pop();
    }
    self.reset_cursor();
    self.scroll_offset = 0;
    return value;
  }
}
