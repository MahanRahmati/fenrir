use fenrir_core::tool_view::{
  ToolCallView, tool_call_view, tool_result_boxed, tool_result_label,
};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

use crate::tui::container::Container;
use crate::tui::markdown;
use crate::tui::utils::truncation::{display_width, truncate_end};
use crate::tui::{horizontal_padding, is_narrow};
use fenrir_core::tool_manager::{
  ToolPreview, ToolPreviewLine, ToolPreviewLineKind,
};

const TEXT_EXTRA_PADDING: u16 = 1;
const GUIDE: &str = "   │ ";
const GUIDE_WIDTH: u16 = 4;
const MESSAGE_GAP: usize = 1;
const TURN_GAP: usize = 2;

#[derive(PartialEq)]
pub enum Role {
  User,
  Assistant,
  Reasoning,
  ToolCall,
  ToolResult,
  SubagentTask,
  SubagentReport,
  Compaction,
  Duration,
  Error,
}

impl Role {
  fn horizontal_padding(&self, width: u16) -> u16 {
    let padding = horizontal_padding(width);
    return match self {
      Role::User | Role::ToolCall | Role::ToolResult | Role::Compaction => {
        padding
      }
      Role::Assistant
      | Role::Reasoning
      | Role::SubagentTask
      | Role::SubagentReport
      | Role::Duration
      | Role::Error => padding + TEXT_EXTRA_PADDING,
    };
  }
}

pub struct MessageItem {
  text: String,
  role: Role,
  error: bool,
  depth: u16,
  expanded: bool,
  reasoning_done: bool,
  tool_call_id: Option<String>,
  tool_name: Option<String>,
  tool_view: ToolCallView,
  tool_progress: Option<String>,
  tool_result: Option<(String, bool)>,
  markdown: markdown::Renderer,
  wrapped: Option<(u16, Vec<Line<'static>>)>,
}

impl MessageItem {
  pub fn new(text: String, role: Role) -> Self {
    return Self {
      text,
      role,
      error: false,
      depth: 0,
      expanded: true,
      reasoning_done: false,
      tool_call_id: None,
      tool_name: None,
      tool_view: ToolCallView::default(),
      tool_progress: None,
      tool_result: None,
      markdown: markdown::Renderer::new(),
      wrapped: None,
    };
  }

  pub fn with_error(mut self, error: bool) -> Self {
    self.error = error;
    self.wrapped = None;
    return self;
  }

  pub fn with_depth(mut self, depth: u16) -> Self {
    self.depth = depth;
    self.wrapped = None;
    return self;
  }

  pub fn with_expanded(mut self, expanded: bool) -> Self {
    self.expanded = expanded;
    self.wrapped = None;
    return self;
  }

  pub fn with_reasoning_done(mut self, reasoning_done: bool) -> Self {
    self.reasoning_done = reasoning_done;
    self.wrapped = None;
    return self;
  }

  pub fn depth(&self) -> u16 {
    return self.depth;
  }

  pub fn text(&self) -> &str {
    return &self.text;
  }

  pub fn spacing_before(&self, previous: Option<&Self>) -> usize {
    let Some(previous) = previous else {
      return 0;
    };
    if self.depth > 0 && previous.depth > 0 {
      return 0;
    }
    if self.role == Role::User {
      return TURN_GAP;
    }
    return MESSAGE_GAP;
  }

  pub fn new_tool_call(
    id: String,
    name: String,
    arguments: String,
    preview: Option<ToolPreview>,
  ) -> Self {
    let tool_view = tool_call_view(&name, &arguments, preview.as_ref());
    return Self {
      text: String::new(),
      role: Role::ToolCall,
      error: false,
      depth: 0,
      expanded: true,
      reasoning_done: false,
      tool_call_id: Some(id),
      tool_name: Some(name),
      tool_view,
      tool_progress: None,
      tool_result: None,
      markdown: markdown::Renderer::new(),
      wrapped: None,
    };
  }

  pub fn set_tool_progress(&mut self, progress: Option<String>) {
    if self.tool_progress == progress {
      return;
    }
    self.tool_progress = progress;
    self.wrapped = None;
  }

  pub fn push_tool_result(&mut self, result: String, error: bool) {
    self.tool_progress = None;
    self.tool_result = Some((result, error));
    self.wrapped = None;
  }

  pub fn is_pending_tool_call(&self, id: &str) -> bool {
    return self.role == Role::ToolCall
      && self.tool_call_id.as_deref() == Some(id)
      && self.tool_result.is_none();
  }

  fn horizontal_padding(&self, width: u16) -> u16 {
    if self.role == Role::ToolCall {
      return self.role.horizontal_padding(width) + TEXT_EXTRA_PADDING;
    }
    return self.role.horizontal_padding(width);
  }

  pub fn lines(&mut self, width: u16) -> &[Line<'static>] {
    let is_cached = self
      .wrapped
      .as_ref()
      .is_some_and(|(cached_width, _)| *cached_width == width);
    if !is_cached {
      let padding = self.horizontal_padding(width);
      let left_padding = if self.depth > 0 { 0 } else { padding };
      let right_padding = padding;
      let guide_width = GUIDE_WIDTH.saturating_mul(self.depth);
      let inner_width = width
        .saturating_sub(left_padding)
        .saturating_sub(right_padding)
        .saturating_sub(guide_width);
      let mut lines = match self.role {
        Role::User => self.user_list_item().render_lines(inner_width),
        Role::Assistant | Role::SubagentTask => {
          self.markdown_lines(inner_width)
        }
        Role::Reasoning => self.reasoning_lines(inner_width),
        Role::ToolCall => self.tool_call_lines(inner_width, is_narrow(width)),
        Role::ToolResult => self.tool_result_lines(inner_width),
        Role::SubagentReport if self.error => {
          self.error_list_item().render_lines(inner_width)
        }
        Role::SubagentReport => self.markdown_lines(inner_width),
        Role::Compaction => self.compaction_lines(inner_width),
        Role::Duration => self.duration_list_item().render_lines(inner_width),
        Role::Error => self.error_list_item().render_lines(inner_width),
      };
      if lines.is_empty() {
        lines.push(Line::default());
      }
      if left_padding > 0 {
        let padding = " ".repeat(left_padding as usize);
        for line in &mut lines {
          line.spans.insert(0, Span::raw(padding.clone()));
        }
      }
      if self.depth > 0 {
        let guide = Span::styled(
          GUIDE.repeat(self.depth as usize),
          Style::default().dim(),
        );
        for line in &mut lines {
          line.spans.insert(0, guide.clone());
        }
      }
      self.wrapped = Some((width, lines));
    }
    return &self
      .wrapped
      .as_ref()
      .expect("wrapped lines are always present")
      .1;
  }

  fn user_list_item(&self) -> Container<'static> {
    return Container::builder(self.text.clone())
      .color(Color::Yellow)
      .build();
  }

  fn reasoning_lines(&mut self, width: u16) -> Vec<Line<'static>> {
    let style = Style::default().dim();
    let label = match (self.reasoning_done, self.expanded) {
      (true, true) => "- Thought",
      (true, false) => "+ Thought",
      (false, true) => "- Thinking",
      (false, false) => "+ Thinking",
    };
    let mut lines = vec![Line::from(Span::styled(label, style))];
    if self.expanded {
      let body = self.markdown.render(&self.text, width);
      let body: Vec<Line<'static>> = body
        .into_iter()
        .map(|line| line.patch_style(style))
        .collect();
      lines.extend(body);
    }
    return lines;
  }

  fn markdown_lines(&mut self, width: u16) -> Vec<Line<'static>> {
    return self.markdown.render(&self.text, width);
  }

  fn compaction_lines(&self, width: u16) -> Vec<Line<'static>> {
    let inner_width = width.saturating_sub(2);
    let body = markdown::render(&self.text, inner_width);
    return Container::builder(body)
      .title(" Compaction")
      .color(Color::Magenta)
      .trim(false)
      .build()
      .render_lines(width);
  }

  fn error_list_item(&self) -> Container<'static> {
    return Container::builder(self.text.clone())
      .borderless()
      .style(Style::default().fg(Color::Red))
      .build();
  }

  fn duration_list_item(&self) -> Container<'static> {
    return Container::builder(self.text.clone())
      .borderless()
      .style(Style::default().dim())
      .build();
  }

  fn tool_result_lines(&self, width: u16) -> Vec<Line<'static>> {
    return Container::builder(self.text.clone())
      .borderless()
      .style(if self.error {
        Style::default().fg(Color::Red)
      } else {
        Style::default().dim()
      })
      .build()
      .render_lines(width);
  }

  fn tool_call_lines(&self, width: u16, narrow: bool) -> Vec<Line<'static>> {
    let view = &self.tool_view;
    let (icon_style, label_style) = match &self.tool_result {
      None => (Style::default(), Style::default()),
      Some((_, false)) => (Style::default().fg(Color::Green), Style::default()),
      Some((_, true)) => (
        Style::default().fg(Color::Red),
        Style::default().fg(Color::Red),
      ),
    };
    let label = match (&self.tool_name, &self.tool_result) {
      (Some(name), Some((result, false))) => {
        tool_result_label(name, view, result)
          .unwrap_or_else(|| view.label.clone())
      }
      _ => view.label.clone(),
    };
    let icon = format!("{} ", view.icon);
    let max_width = width.saturating_sub(display_width(&icon) as u16) as usize;
    let mut lines: Vec<Line<'static>> =
      if narrow && display_width(&label) > max_width {
        match label.split_once(' ') {
          Some((action, rest)) => {
            let mut lines = vec![Line::from(vec![
              Span::styled(icon, icon_style),
              Span::styled(truncate_end(action, max_width), label_style),
            ])];
            let continuation_width = width.saturating_sub(2).max(1) as usize;
            let wrapped = markdown::wrap(
              vec![(rest.to_string(), label_style)],
              continuation_width,
            );
            for mut line in wrapped {
              line.spans.insert(0, Span::raw("  "));
              lines.push(line);
            }
            lines
          }
          None => vec![Line::from(vec![
            Span::styled(icon, icon_style),
            Span::styled(truncate_end(&label, max_width), label_style),
          ])],
        }
      } else {
        vec![Line::from(vec![
          Span::styled(icon, icon_style),
          Span::styled(truncate_end(&label, max_width), label_style),
        ])]
      };
    if let Some(progress) = &self.tool_progress
      && self.tool_result.is_none()
    {
      let max_width = width.saturating_sub(2) as usize;
      lines.push(Line::from(Span::styled(
        format!("  {}", truncate_end(progress, max_width)),
        Style::default().dim(),
      )));
    }
    for (index, group) in hunk_groups(&view.body).iter().enumerate() {
      if index > 0 {
        lines.push(Line::default());
      }
      let number_width = gutter_width(group);
      let group_lines: Vec<Line<'static>> = group
        .iter()
        .map(|line| preview_line(line, number_width))
        .collect();
      lines.extend(boxed_lines(group_lines, width));
    }

    if let Some((result, error)) = &self.tool_result
      && (view.show_result || *error)
    {
      let result_lines: Vec<Line<'static>> = result
        .lines()
        .map(|line| Line::from(line.to_string()))
        .collect();
      let boxed = !*error
        && !result.is_empty()
        && self.tool_name.as_deref().is_some_and(tool_result_boxed);
      if boxed {
        lines.extend(boxed_lines(result_lines, width));
      } else {
        let style = if *error {
          Style::default().fg(Color::Red)
        } else {
          Style::default().dim()
        };
        lines
          .extend(result_lines.into_iter().map(|line| line.patch_style(style)));
      }
    }
    return lines;
  }

  pub fn is_reasoning(&self) -> bool {
    return self.role == Role::Reasoning;
  }

  pub fn finish_reasoning(&mut self) {
    if self.role != Role::Reasoning || self.reasoning_done {
      return;
    }
    self.reasoning_done = true;
    self.expanded = false;
    self.wrapped = None;
  }

  pub fn toggle_expanded(&mut self) {
    self.expanded = !self.expanded;
    self.wrapped = None;
  }

  pub fn is_assistant(&self) -> bool {
    return self.role == Role::Assistant;
  }

  pub fn push_string(&mut self, text: &str) {
    self.text.push_str(text);
    self.wrapped = None;
  }

  pub fn clear_markdown_cache(&mut self) {
    self.markdown.clear();
  }
}

fn preview_line(line: &ToolPreviewLine, number_width: usize) -> Line<'static> {
  let mut spans = vec![Span::raw("  ")];
  let line_style = match line.kind {
    ToolPreviewLineKind::Added => Style::default().fg(Color::Green),
    ToolPreviewLineKind::Removed => Style::default().fg(Color::Red),
    _ => Style::default(),
  };

  let marker = match line.kind {
    ToolPreviewLineKind::Added => Some(("+", line_style)),
    ToolPreviewLineKind::Removed => Some(("-", line_style)),
    ToolPreviewLineKind::Context => Some((" ", Style::default())),
    _ => None,
  };
  if let Some((marker, style)) = marker {
    spans.push(Span::styled(format!("{marker} "), style));
  }

  if let Some(number) = line.line_number {
    let number_style = match line.kind {
      ToolPreviewLineKind::Added | ToolPreviewLineKind::Plain => {
        Style::default().fg(Color::Green)
      }
      ToolPreviewLineKind::Removed => Style::default().fg(Color::Red),
      _ => Style::default().dim(),
    };
    spans.push(Span::styled(
      format!("{number:>number_width$} "),
      number_style,
    ));
    let separator_style = match line.kind {
      ToolPreviewLineKind::Added | ToolPreviewLineKind::Removed => line_style,
      _ => Style::default().dim(),
    };
    spans.push(Span::styled("│ ", separator_style));
  }

  let text_style = match line.kind {
    ToolPreviewLineKind::Added | ToolPreviewLineKind::Removed => line_style,
    ToolPreviewLineKind::Warning => Style::default().fg(Color::Yellow),
    ToolPreviewLineKind::Header | ToolPreviewLineKind::Hunk => {
      Style::default().dim()
    }
    _ => Style::default(),
  };
  let text = line.text.replace('\t', "    ");
  spans.push(Span::styled(text, text_style));
  return Line::from(spans);
}

fn hunk_groups(body: &[ToolPreviewLine]) -> Vec<Vec<&ToolPreviewLine>> {
  let mut groups: Vec<Vec<&ToolPreviewLine>> = Vec::new();
  let mut current: Vec<&ToolPreviewLine> = Vec::new();
  for line in body {
    if line.kind == ToolPreviewLineKind::Hunk {
      if !current.is_empty() {
        groups.push(std::mem::take(&mut current));
      }
    } else {
      current.push(line);
    }
  }
  if !current.is_empty() {
    groups.push(current);
  }
  return groups;
}

fn gutter_width(lines: &[&ToolPreviewLine]) -> usize {
  return lines
    .iter()
    .filter_map(|line| line.line_number)
    .map(|number| number.to_string().len())
    .max()
    .unwrap_or(1);
}

fn boxed_lines(lines: Vec<Line<'static>>, width: u16) -> Vec<Line<'static>> {
  let padded: Vec<Line<'static>> = lines
    .into_iter()
    .map(|mut line| {
      line.spans.insert(0, Span::raw(" "));
      line
    })
    .collect();
  return Container::builder(padded)
    .color(Color::DarkGray)
    .trim(false)
    .build()
    .render_lines(width);
}
