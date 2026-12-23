use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::tui::spinner::Spinner;
use crate::tui::utils::truncation::{Truncation, display_width, truncate};
use fenrir_core::provider_manager::ChatUsage;
use fenrir_core::utils::path;
use fenrir_core::utils::usage::format_usage;

const PADDING: usize = 1;
const GAP: usize = 1;
const PATH_STYLE: Style = Style::new().fg(Color::Gray);
const SPINNER_STYLE: Style = Style::new().fg(Color::Gray);
const RETRY_STYLE: Style = Style::new().fg(Color::Red);
const SUBAGENT_STYLE: Style = Style::new().fg(Color::Cyan);
const USAGE_STYLE: Style = Style::new().fg(Color::Gray);

enum State {
  Idle,
  Processing(Spinner),
}

struct RetryStatus {
  attempt: u32,
  max_attempts: u32,
  delay_seconds: u64,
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
  usage: Option<ChatUsage>,
  context_window: Option<u64>,
  subagents: usize,
  retry: Option<RetryStatus>,
  state: State,
}

impl StatusLine {
  pub fn new(cwd: &str) -> Self {
    return Self {
      cwd: cwd.to_owned(),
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
