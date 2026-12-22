use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::tui::spinner::Spinner;
use fenrir_core::provider_manager::ChatUsage;
use fenrir_core::utils::path;
use fenrir_core::utils::usage::format_usage;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const PADDING: usize = 1;
const GAP: usize = 1;
const PATH_STYLE: Style = Style::new().fg(Color::Gray);
const SPINNER_STYLE: Style = Style::new().fg(Color::Gray);
const RETRY_STYLE: Style = Style::new().fg(Color::Red);
const SUBAGENT_STYLE: Style = Style::new().fg(Color::Cyan);
const USAGE_STYLE: Style = Style::new().fg(Color::Gray);
const VERSION_STYLE: Style = Style::new().fg(Color::DarkGray);

enum State {
  Idle,
  Processing(Spinner),
}

struct RetryStatus {
  attempt: u32,
  max_attempts: u32,
  delay_seconds: u64,
}

#[derive(Clone, Copy)]
enum Truncation {
  Start,
  End,
  PathStart,
}

struct Segment {
  text: String,
  style: Style,
}

impl Segment {
  fn new(text: impl Into<String>, style: Style) -> Self {
    return Self {
      text: text.into(),
      style,
    };
  }

  fn width(&self) -> usize {
    return display_width(&self.text);
  }

  fn truncated(self, max: usize, truncation: Truncation) -> Self {
    return Self {
      text: truncate(&self.text, max, truncation),
      style: self.style,
    };
  }

  fn into_span(self) -> Span<'static> {
    return Span::styled(self.text, self.style);
  }
}

pub struct StatusLine {
  cwd: String,
  version: &'static str,
  usage: Option<ChatUsage>,
  context_window: Option<u64>,
  subagents: usize,
  retry: Option<RetryStatus>,
  state: State,
}

impl StatusLine {
  pub fn new(cwd: &str) -> Self {
    let version = env!("CARGO_PKG_VERSION");
    return Self {
      cwd: cwd.to_owned(),
      version,
      usage: None,
      context_window: None,
      subagents: 0,
      retry: None,
      state: State::Idle,
    };
  }

  pub fn set_usage(
    &mut self,
    usage: Option<ChatUsage>,
    context_window: Option<u64>,
  ) {
    self.usage = usage;
    self.context_window = context_window;
  }

  pub fn update_subagents(&mut self, delta: i32) {
    self.subagents = if delta >= 0 {
      self.subagents.saturating_add(delta as usize)
    } else {
      self.subagents.saturating_sub(delta.unsigned_abs() as usize)
    };
  }

  pub fn reset_subagents(&mut self) {
    self.subagents = 0;
  }

  pub fn set_processing(&mut self, processing: bool) {
    self.state = if processing {
      State::Processing(Spinner::new())
    } else {
      State::Idle
    };
    self.retry = None;
  }

  pub fn is_animating(&self) -> bool {
    return matches!(&self.state, State::Processing(_));
  }

  pub fn set_retrying(
    &mut self,
    attempt: u32,
    max_attempts: u32,
    delay_seconds: u64,
  ) {
    self.retry = Some(RetryStatus {
      attempt,
      max_attempts,
      delay_seconds,
    });
  }

  pub fn clear_retrying(&mut self) {
    self.retry = None;
  }

  fn left_segments(&self, budget: usize) -> Vec<Segment> {
    if budget == 0 {
      return Vec::new();
    }
    let spinner = match &self.state {
      State::Processing(spinner) => {
        Some(Segment::new(spinner.frame(), SPINNER_STYLE))
      }
      State::Idle => None,
    };
    let retry = match &self.state {
      State::Processing(_) => self.retry.as_ref(),
      State::Idle => None,
    };
    let (body, truncation) = match retry {
      Some(retry) => (
        Segment::new(
          format!(
            "retrying {}/{} in {}s",
            retry.attempt, retry.max_attempts, retry.delay_seconds
          ),
          RETRY_STYLE,
        ),
        Truncation::End,
      ),
      None => (
        Segment::new(path::to_relative_path(&self.cwd), PATH_STYLE),
        Truncation::PathStart,
      ),
    };
    return fit_left(spinner, body, truncation, budget);
  }

  fn right_segments(&self) -> Vec<Segment> {
    let mut segments = Vec::new();
    if self.subagents > 0 {
      let label = if self.subagents == 1 {
        "1 Subagent".to_string()
      } else {
        format!("{} Subagents", self.subagents)
      };
      segments.push(Segment::new(label, SUBAGENT_STYLE));
    }
    if let Some(usage) = self
      .usage
      .and_then(|u| format_usage(u.prompt_tokens, self.context_window))
    {
      segments.push(Segment::new(usage, USAGE_STYLE));
    }
    segments.push(Segment::new(format!("v{}", self.version), VERSION_STYLE));
    return segments;
  }

  pub fn draw(&self, width: u16) -> Paragraph<'_> {
    let available = (width as usize).saturating_sub(PADDING * 2);
    let right = self.right_segments();
    let right_width = segments_width(&right);
    let left_budget = available.saturating_sub(right_width.saturating_add(GAP));
    let left = self.left_segments(left_budget);
    let left_width = segments_width(&left);
    let spacer_width = available.saturating_sub(left_width + right_width);

    let mut spans = vec![Span::raw(" ".repeat(PADDING))];
    push_segments(&mut spans, left);
    spans.push(Span::raw(" ".repeat(spacer_width)));
    push_segments(&mut spans, right);
    spans.push(Span::raw(" ".repeat(PADDING)));
    return Paragraph::new(Line::from(spans));
  }
}

fn fit_left(
  spinner: Option<Segment>,
  body: Segment,
  truncation: Truncation,
  budget: usize,
) -> Vec<Segment> {
  let Some(spinner) = spinner else {
    return vec![body.truncated(budget, truncation)];
  };
  let spinner_width = spinner.width();
  if spinner_width >= budget {
    return vec![spinner.truncated(budget, Truncation::End)];
  }
  let body_budget = budget.saturating_sub(spinner_width + GAP);
  if body_budget == 0 {
    return vec![spinner];
  }
  return vec![spinner, body.truncated(body_budget, truncation)];
}

fn push_segments(spans: &mut Vec<Span<'static>>, segments: Vec<Segment>) {
  for (index, segment) in segments.into_iter().enumerate() {
    if index > 0 {
      spans.push(Span::raw(" ".repeat(GAP)));
    }
    spans.push(segment.into_span());
  }
}

fn segments_width(segments: &[Segment]) -> usize {
  let text: usize = segments.iter().map(Segment::width).sum();
  return text + segments.len().saturating_sub(1) * GAP;
}

fn display_width(text: &str) -> usize {
  return UnicodeWidthStr::width(text);
}

fn take_within(chars: impl Iterator<Item = char>, max_width: usize) -> String {
  let mut result = String::new();
  let mut width = 0;
  for character in chars {
    let character_width = UnicodeWidthChar::width(character).unwrap_or(0);
    if width + character_width > max_width {
      break;
    }
    result.push(character);
    width += character_width;
  }
  return result;
}

fn truncate(text: &str, max: usize, truncation: Truncation) -> String {
  if display_width(text) <= max {
    return text.to_string();
  }
  if max == 0 {
    return String::new();
  }
  if max == 1 {
    return "…".to_string();
  }
  let budget = max - 1;
  return match truncation {
    Truncation::Start => {
      let tail = take_within(text.chars().rev(), budget);
      let mut result = String::from("…");
      result.extend(tail.chars().rev());
      result
    }
    Truncation::End => {
      let mut result = take_within(text.chars(), budget);
      result.push('…');
      result
    }
    Truncation::PathStart => truncate_path_start(text, max),
  };
}

fn truncate_path_start(text: &str, max: usize) -> String {
  let (root, rest) = if let Some(rest) = text.strip_prefix("~/") {
    ("~/", rest)
  } else if let Some(rest) = text.strip_prefix('/') {
    ("/", rest)
  } else {
    ("", text)
  };
  let components: Vec<&str> = rest
    .split('/')
    .filter(|component| !component.is_empty())
    .collect();
  let prefix_width = display_width(root) + display_width("…/");
  if components.is_empty() || prefix_width >= max {
    return truncate(text, max, Truncation::Start);
  }
  let budget = max - prefix_width;
  let mut tail = Vec::new();
  let mut tail_width = 0;
  for component in components.iter().rev() {
    let component_width = display_width(component);
    let separator = usize::from(!tail.is_empty());
    if tail_width + separator + component_width > budget {
      break;
    }
    tail.push(*component);
    tail_width += separator + component_width;
  }
  if tail.is_empty() {
    let last = components[components.len() - 1];
    return format!("{root}…/{}", truncate(last, budget, Truncation::End));
  }
  tail.reverse();
  return format!("{root}…/{}", tail.join("/"));
}
