use std::collections::{HashMap, HashSet};

use ratatui::Frame;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{
  Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::tui::TOP_PADDING;
use crate::tui::icon::BORDER_VERTICAL;
use crate::tui::message_item::{MessageItem, Role};
use fenrir_core::session_manager::Message;
use fenrir_core::tool_manager::{
  ToolPreview, runs_subagent, tool::parse_tool_params,
};
use fenrir_core::utils::duration::{elapsed_seconds, finished_in, working_for};

struct WorkingTimer {
  started_at: i64,
}

pub struct MessagesList {
  messages: Vec<MessageItem>,
  offset: usize,
  follow: bool,
  viewport_height: u16,
  line_count: usize,
  list_area: Rect,
  line_ranges: Vec<(usize, usize, usize)>,
  expanded_reasoning: bool,
  subagent_calls: HashSet<String>,
  subagent_streams: HashMap<String, usize>,
  working: Option<WorkingTimer>,
}

impl MessagesList {
  pub fn new(expanded_reasoning: bool) -> Self {
    return Self {
      messages: Vec::new(),
      offset: 0,
      follow: true,
      viewport_height: 0,
      line_count: 0,
      list_area: Rect::default(),
      line_ranges: Vec::new(),
      expanded_reasoning,
      subagent_calls: HashSet::new(),
      subagent_streams: HashMap::new(),
      working: None,
    };
  }

  pub fn is_empty(&self) -> bool {
    return self.messages.is_empty();
  }

  pub fn is_animating(&self) -> bool {
    return self.working.is_some();
  }

  pub fn start_working(&mut self, started_at: i64) {
    self.working = Some(WorkingTimer { started_at });
  }

  pub fn finish_working(&mut self, duration_seconds: u64) {
    self.working = None;
    self.clear_tool_progress();
    let message =
      MessageItem::new(finished_in(duration_seconds), Role::Duration);
    self.messages.push(message);
  }

  pub fn clear_working(&mut self) {
    self.working = None;
    self.clear_tool_progress();
  }

  fn clear_tool_progress(&mut self) {
    for message in &mut self.messages {
      message.set_tool_progress(None);
    }
  }

  pub fn draw(&mut self, frame: &mut Frame, area: Rect) {
    self.line_ranges.clear();
    let gaps: Vec<usize> = self
      .messages
      .iter()
      .enumerate()
      .map(|(index, message)| {
        let previous = index.checked_sub(1).map(|i| &self.messages[i]);
        return message.spacing_before(previous);
      })
      .collect();
    let mut line_count = 0;
    let last_index = self.messages.len().saturating_sub(1);
    for (index, message) in self.messages.iter_mut().enumerate() {
      line_count += gaps[index];
      let start = line_count;
      let height = message.lines(area.width).len();
      self.line_ranges.push((index, start, start + height));
      line_count += height;
      if index != last_index {
        message.clear_markdown_cache();
      }
    }

    let working = self.working.as_ref().map(|working| {
      let text = working_for(elapsed_seconds(working.started_at));
      let mut message = MessageItem::new(text, Role::Duration);
      let gap = message.spacing_before(self.messages.last());
      let lines = message.lines(area.width).to_vec();
      return (gap, lines);
    });
    let working_gap = working.as_ref().map_or(0, |(gap, _)| *gap);
    let working_lines = working.as_ref().map(|(_, lines)| lines);
    let working_gap_start = line_count;
    let working_start = line_count + working_gap;
    let working_end =
      working_start + working_lines.as_ref().map_or(0, |lines| lines.len());
    line_count = working_end;

    self.line_count = line_count;
    let scrollable = line_count > area.height as usize;
    let top_padding = if scrollable && area.height > TOP_PADDING {
      TOP_PADDING
    } else {
      0
    };
    self.viewport_height = area.height.saturating_sub(top_padding);
    let max_offset = self.max_offset();
    if self.follow {
      self.offset = max_offset;
    } else {
      self.offset = self.offset.min(max_offset);
      self.follow = self.offset >= max_offset;
    }

    let visible_height = line_count
      .saturating_sub(self.offset)
      .min(self.viewport_height as usize);
    let list_height = visible_height as u16;
    let list_area = Rect::new(
      area.x,
      area.y + area.height.saturating_sub(list_height),
      area.width,
      list_height,
    );
    self.list_area = list_area;

    if visible_height > 0 {
      let start = self.offset;
      let end = start + visible_height;
      let mut lines: Vec<Line<'static>> = Vec::with_capacity(visible_height);
      for (index, message) in self.messages.iter_mut().enumerate() {
        let (_, message_start, message_end) = self.line_ranges[index];
        let gap_start = message_start - gaps[index];
        if gap_start < end && message_start > start {
          let from = start.max(gap_start);
          let to = end.min(message_start);
          for _ in from..to {
            lines.push(Line::default());
          }
        }
        if message_end <= start || message_start >= end {
          continue;
        }
        let from = start.saturating_sub(message_start);
        let to = (end - message_start).min(message_end - message_start);
        lines.extend_from_slice(&message.lines(area.width)[from..to]);
      }
      if let Some(working_lines) = &working_lines {
        if working_gap > 0 && working_gap_start < end && working_start > start {
          let from = start.max(working_gap_start);
          let to = end.min(working_start);
          for _ in from..to {
            lines.push(Line::default());
          }
        }
        if working_end > start && working_start < end {
          let from = start.saturating_sub(working_start);
          let to = (end - working_start).min(working_lines.len());
          if from < to {
            lines.extend_from_slice(&working_lines[from..to]);
          }
        }
      }
      frame.render_widget(Paragraph::new(lines), list_area);
    }

    let viewport_height = self.viewport_height as usize;
    if line_count > viewport_height {
      let scrollbar_length = line_count - viewport_height + 1;
      let mut scrollbar_state = ScrollbarState::new(scrollbar_length)
        .viewport_content_length(viewport_height)
        .position(self.offset);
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

  pub fn handle_mouse(&mut self, mouse: &MouseEvent) {
    match mouse.kind {
      MouseEventKind::ScrollUp => self.scroll_older(),
      MouseEventKind::ScrollDown => self.scroll_newer(),
      MouseEventKind::Down(MouseButton::Left) => {
        self.toggle_reasoning(mouse.column, mouse.row);
      }
      _ => {}
    }
  }

  fn toggle_reasoning(&mut self, column: u16, row: u16) {
    if !self.list_area.contains(Position::new(column, row)) {
      return;
    }
    if self.line_count > self.viewport_height as usize
      && column == self.list_area.right().saturating_sub(1)
    {
      return;
    }
    let visible_row = (row - self.list_area.y) as usize;
    let line = self.offset + visible_row;
    let index = self
      .line_ranges
      .iter()
      .find(|(_, start, end)| line >= *start && line < *end)
      .map(|(index, _, _)| *index);
    if let Some(index) = index
      && let Some(message) = self.messages.get_mut(index)
      && message.is_reasoning()
    {
      message.toggle_expanded();
    }
  }

  fn max_offset(&self) -> usize {
    return self
      .line_count
      .saturating_sub(self.viewport_height as usize);
  }

  fn scroll_older(&mut self) {
    self.offset = self.offset.saturating_sub(1);
    self.follow = false;
  }

  fn scroll_newer(&mut self) {
    let max_offset = self.max_offset();
    self.offset = (self.offset + 1).min(max_offset);
    self.follow = self.offset >= max_offset;
  }

  pub fn scroll_page_older(&mut self) {
    let amount = (self.viewport_height / 2).max(1) as usize;
    self.offset = self.offset.saturating_sub(amount);
    self.follow = false;
  }

  pub fn scroll_page_newer(&mut self) {
    let amount = (self.viewport_height / 2).max(1) as usize;
    let max_offset = self.max_offset();
    self.offset = (self.offset + amount).min(max_offset);
    self.follow = self.offset >= max_offset;
  }

  pub fn add_message(&mut self, message: String) {
    let message = MessageItem::new(message, Role::User);
    self.messages.push(message);
  }

  pub fn add_error(&mut self, message: String) {
    let message = MessageItem::new(message, Role::Error);
    self.messages.push(message);
  }

  pub fn add_tool_call(
    &mut self,
    id: String,
    name: String,
    arguments: String,
    preview: Option<ToolPreview>,
  ) {
    let is_subagent = runs_subagent(&name);
    let task = if is_subagent {
      subagent_task(&arguments)
    } else {
      None
    };
    if is_subagent {
      self.subagent_calls.insert(id.clone());
    }
    self.finish_last_reasoning();
    let message = MessageItem::new_tool_call(id, name, arguments, preview);
    self.messages.push(message);
    if let Some(task) = task {
      self.add_subagent_task(&task);
    }
  }

  pub fn add_tool_result(&mut self, id: String, result: String, error: bool) {
    if self.subagent_calls.remove(&id) {
      self.add_subagent_report(&id, result, error);
      return;
    }
    self.subagent_streams.remove(&id);
    if let Some(call) = self.pending_tool_call(0, &id) {
      call.push_tool_result(result, error);
    } else {
      let message =
        MessageItem::new(result, Role::ToolResult).with_error(error);
      self.messages.push(message);
    }
  }

  pub fn set_tool_progress(&mut self, depth: u16, id: &str, progress: String) {
    if let Some(call) = self.pending_tool_call(depth, id) {
      call.set_tool_progress(Some(progress));
    }
  }

  fn pending_tool_call(
    &mut self,
    depth: u16,
    id: &str,
  ) -> Option<&mut MessageItem> {
    return self.messages.iter_mut().rev().find(|message| {
      message.depth() == depth && message.is_pending_tool_call(id)
    });
  }

  pub fn add_subagent_token(
    &mut self,
    tool_call_id: &str,
    text: &str,
    reasoning: bool,
  ) {
    let role = if reasoning {
      Role::Reasoning
    } else {
      self.finish_subagent_reasoning(tool_call_id);
      Role::Assistant
    };
    let index =
      self
        .subagent_streams
        .get(tool_call_id)
        .copied()
        .filter(|index| {
          self.messages.get(*index).is_some_and(|message| {
            message.depth() == 1
              && if reasoning {
                message.is_reasoning()
              } else {
                message.is_assistant()
              }
          })
        });
    match index {
      Some(index) => {
        if let Some(message) = self.messages.get_mut(index) {
          message.push_string(text);
        }
      }
      None => {
        let message = MessageItem::new(String::new(), role)
          .with_depth(1)
          .with_expanded(if reasoning {
            self.expanded_reasoning
          } else {
            true
          });
        self.messages.push(message);
        let index = self.messages.len() - 1;
        self
          .subagent_streams
          .insert(tool_call_id.to_string(), index);
        if let Some(message) = self.messages.get_mut(index) {
          message.push_string(text);
        }
      }
    }
  }

  pub fn add_subagent_tool_call(
    &mut self,
    tool_call_id: &str,
    id: String,
    name: String,
    arguments: String,
    preview: Option<ToolPreview>,
  ) {
    self.finish_subagent_reasoning(tool_call_id);
    self.subagent_streams.remove(tool_call_id);
    let message =
      MessageItem::new_tool_call(id, name, arguments, preview).with_depth(1);
    self.messages.push(message);
  }

  pub fn add_subagent_tool_result(
    &mut self,
    tool_call_id: &str,
    id: String,
    result: String,
    error: bool,
  ) {
    self.finish_subagent_reasoning(tool_call_id);
    self.subagent_streams.remove(tool_call_id);
    if let Some(call) = self.pending_tool_call(1, &id) {
      call.push_tool_result(result, error);
    } else {
      let message = MessageItem::new(result, Role::ToolResult)
        .with_error(error)
        .with_depth(1);
      self.messages.push(message);
    }
  }

  pub fn add_subagent_retry(
    &mut self,
    tool_call_id: &str,
    attempt: u32,
    max_attempts: u32,
    delay_seconds: u64,
  ) {
    self.finish_subagent_reasoning(tool_call_id);
    self.subagent_streams.remove(tool_call_id);
    let message = MessageItem::new(
      format!(
        "Retrying in {delay_seconds}s (attempt {attempt}/{max_attempts})"
      ),
      Role::Duration,
    )
    .with_depth(1);
    self.messages.push(message);
  }

  pub fn add_subagent_report(
    &mut self,
    tool_call_id: &str,
    result: String,
    error: bool,
  ) {
    self.finish_subagent_reasoning(tool_call_id);
    self.subagent_streams.remove(tool_call_id);
    let report = result.trim();
    let duplicate = !report.is_empty()
      && self.messages.last().is_some_and(|last| {
        last.depth() == 1 && last.is_assistant() && last.text().trim() == report
      });
    if !report.is_empty() && !duplicate {
      let message = MessageItem::new(result, Role::SubagentReport)
        .with_error(error)
        .with_depth(1);
      self.messages.push(message);
    }
  }

  fn add_subagent_task(&mut self, task: &str) {
    let task = task.trim();
    if task.is_empty() {
      return;
    }
    let message =
      MessageItem::new(task.to_string(), Role::SubagentTask).with_depth(1);
    self.messages.push(message);
  }

  pub fn add_summary(&mut self, summary: String) {
    let message = MessageItem::new(summary, Role::Compaction);
    self.messages.push(message);
  }

  pub fn ensure_reasoning_line(&mut self) {
    if self
      .messages
      .last()
      .is_none_or(|last| last.depth() != 0 || !last.is_reasoning())
    {
      let message = MessageItem::new(String::new(), Role::Reasoning)
        .with_expanded(self.expanded_reasoning);
      self.messages.push(message);
    }
  }

  pub fn ensure_content_line(&mut self) {
    self.finish_last_reasoning();
    if self
      .messages
      .last()
      .is_none_or(|last| last.depth() != 0 || !last.is_assistant())
    {
      let message = MessageItem::new(String::new(), Role::Assistant);
      self.messages.push(message);
    }
  }

  pub fn finish_reasoning(&mut self) {
    for message in &mut self.messages {
      message.finish_reasoning();
    }
  }

  fn finish_last_reasoning(&mut self) {
    if let Some(message) = self
      .messages
      .iter_mut()
      .rev()
      .find(|message| message.depth() == 0 && message.is_reasoning())
    {
      message.finish_reasoning();
    }
  }

  fn finish_subagent_reasoning(&mut self, tool_call_id: &str) {
    let Some(index) = self.subagent_streams.get(tool_call_id).copied() else {
      return;
    };
    if let Some(message) = self.messages.get_mut(index) {
      message.finish_reasoning();
    }
  }

  pub fn append_to_last_message(&mut self, text: &str) {
    if let Some(last) = self.messages.last_mut()
      && last.depth() == 0
    {
      last.push_string(text);
    } else {
      let message = MessageItem::new(text.to_string(), Role::Assistant);
      self.messages.push(message);
    }
  }

  pub fn update_messages(&mut self, messages: Option<&[Message]>) {
    self.messages.clear();
    self.line_ranges.clear();
    self.subagent_calls.clear();
    self.subagent_streams.clear();
    self.working = None;
    if let Some(messages) = messages {
      let mut i = 0;
      while i < messages.len() {
        let msg = &messages[i];
        if msg.role == "system" {
          i += 1;
          continue;
        }
        if msg.role == "assistant" && msg.tool_calls.is_some() {
          let (id, name, arguments, preview) = msg
            .tool_calls
            .as_ref()
            .and_then(|calls| calls.first())
            .map(|call| {
              (
                call.id.clone(),
                call.function.name.clone(),
                call.function.arguments.clone(),
                call.preview.clone(),
              )
            })
            .unwrap_or_default();
          let is_subagent = runs_subagent(&name);
          let task = if is_subagent {
            subagent_task(&arguments)
          } else {
            None
          };
          let mut item =
            MessageItem::new_tool_call(id, name, arguments, preview);
          let mut report = None;
          if let Some(call_id) = &msg.tool_call_id {
            for (j, result_msg) in messages.iter().enumerate().skip(i + 1) {
              if result_msg.role == "tool"
                && result_msg.tool_call_id.as_deref() == Some(call_id.as_str())
              {
                let content = result_msg
                  .content
                  .strip_prefix("Tool result: ")
                  .unwrap_or(&result_msg.content);
                let error = content.starts_with("Tool error: ");
                if is_subagent {
                  report = Some((content.to_string(), error));
                } else {
                  item.push_tool_result(content.to_string(), error);
                }
                i = j;
                break;
              }
            }
          }
          self.messages.push(item);
          if let Some(task) = task {
            self.add_subagent_task(&task);
          }
          if let Some((content, error)) = report
            && !content.trim().is_empty()
          {
            let message = MessageItem::new(content, Role::SubagentReport)
              .with_error(error)
              .with_depth(1);
            self.messages.push(message);
          }
          i += 1;
          continue;
        }
        if msg.role == "tool" {
          let content = msg
            .content
            .strip_prefix("Tool result: ")
            .unwrap_or(&msg.content);
          let error = content.starts_with("Tool error: ");
          let message = MessageItem::new(content.to_string(), Role::ToolResult)
            .with_error(error);
          self.messages.push(message);
          i += 1;
          continue;
        }
        let role = match msg.role.as_str() {
          "user" => Role::User,
          "assistant" => Role::Assistant,
          "reasoning" => Role::Reasoning,
          _ => {
            i += 1;
            continue;
          }
        };
        let is_reasoning = msg.role == "reasoning";
        let message = MessageItem::new(msg.content.clone(), role)
          .with_reasoning_done(is_reasoning)
          .with_expanded(!is_reasoning);
        self.messages.push(message);
        i += 1;
      }
    }
  }
}

fn subagent_task(arguments: &str) -> Option<String> {
  let mut params = parse_tool_params(arguments);
  let task = params.remove("task").or_else(|| params.remove("goal"))?;
  if task.trim().is_empty() {
    return None;
  }
  return Some(task);
}
