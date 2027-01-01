use std::collections::VecDeque;
use std::io::stdout;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use ratatui::crossterm;
use ratatui::crossterm::event::{
  self, DisableMouseCapture, EnableMouseCapture, Event,
  KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
  PushKeyboardEnhancementFlags,
};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc::{self, Receiver, Sender};
use uuid::Uuid;

use fenrir_core::client::ApiClient;
use fenrir_core::command::Command;
use fenrir_core::engine::protocol::{
  PersonaInfo, ServerEvent, SessionSummary, SessionView, TurnOutcome,
};
use fenrir_core::provider_manager::{Capability, Model};

use crate::tui::Tui;

const INPUT_POLL_INTERVAL: Duration = Duration::from_millis(50);
const TICK_INTERVAL: Duration = Duration::from_millis(50);
const MIN_REDRAW_INTERVAL: Duration = Duration::from_millis(16);

enum Mode {
  Idle,
  Approval {
    session_id: Uuid,
    turn_id: Uuid,
    tool_call_id: String,
  },
  Sessions,
  Personas,
  Models {
    capability: Capability,
  },
}

struct Adapter {
  client: ApiClient,
  tui: Tui,
  terminal: ratatui::DefaultTerminal,
  input: Receiver<Event>,
  input_open: bool,
  mode: Mode,
  pending_lines: VecDeque<String>,
  pending_review_request: Option<u64>,
  current_persona: Option<String>,
  current_model: Option<Model>,
  current_image_model: Option<Model>,
  current_tts_model: Option<Model>,
  prediction_pending: bool,
  predict_after_turn: bool,
  predict_enabled: bool,
  exiting: bool,
  last_redraw: Instant,
}

pub async fn run(
  base_url: &str,
  predict_enabled: bool,
  prompt_history_enabled: bool,
  default_persona: &str,
  expanded_reasoning: bool,
) -> Result<()> {
  let cwd = std::env::current_dir()
    .map(|path| path.display().to_string())
    .unwrap_or_default();
  let client = ApiClient::connect(base_url, &cwd).await?;
  let (input_tx, input_rx) = mpsc::channel(64);
  spawn_input_task(input_tx);
  let mut adapter = Adapter {
    client,
    tui: Tui::new(&cwd, prompt_history_enabled, expanded_reasoning),
    terminal: ratatui::init(),
    input: input_rx,
    input_open: true,
    mode: Mode::Idle,
    pending_lines: VecDeque::new(),
    pending_review_request: None,
    current_persona: None,
    current_model: None,
    current_image_model: None,
    current_tts_model: None,
    prediction_pending: false,
    predict_after_turn: false,
    predict_enabled,
    exiting: false,
    last_redraw: Instant::now(),
  };

  let setup = crossterm::execute!(stdout(), EnableMouseCapture)
    .context("Failed to enable mouse capture")
    .and_then(|_| {
      crossterm::execute!(
        stdout(),
        PushKeyboardEnhancementFlags(
          KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
        )
      )
      .context("Failed to enable keyboard enhancement flags")
    });
  if let Err(e) = setup {
    ratatui::restore();
    return Err(e);
  }

  adapter.tui.set_persona(default_persona);
  if let Ok(defaults) = adapter.client.defaults().await {
    adapter.current_persona = Some(defaults.persona.clone());
    adapter.tui.set_persona(&defaults.persona);
    if let Some(model) = defaults.model {
      adapter.current_model = Some(model.clone());
      adapter.tui.set_model(&model.label());
    }
    adapter.current_image_model = defaults.image_model;
    if let Some(image_model) = &adapter.current_image_model {
      adapter.tui.set_image_model(&image_model.label());
    }
    adapter.current_tts_model = defaults.tts_model;
    if let Some(tts_model) = &adapter.current_tts_model {
      adapter.tui.set_tts_model(&tts_model.label());
    }
  }
  if let Ok(sessions) = adapter.client.sessions().await {
    adapter.tui.update_sessions(sessions);
  }
  if prompt_history_enabled
    && let Ok(prompts) = adapter.client.prompt_history().await
  {
    adapter.tui.set_history(prompts);
  }
  adapter.redraw();

  let result = adapter.run_loop().await;

  let _ = crossterm::execute!(stdout(), DisableMouseCapture);
  let _ = crossterm::execute!(stdout(), PopKeyboardEnhancementFlags);
  ratatui::restore();
  return result;
}

impl Adapter {
  async fn run_loop(&mut self) -> Result<()> {
    let mut sigint = signal(SignalKind::interrupt())
      .context("Failed to register SIGINT signal")?;
    let mut sigterm = signal(SignalKind::terminate())
      .context("Failed to register SIGTERM signal")?;
    let mut ticker = tokio::time::interval(TICK_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut pending_redraw = false;

    loop {
      let mut ticked = false;
      tokio::select! {
        event = self.client.recv() => {
          match event {
            Some(event) => {
              if self.handle_server_event(event).await? {
                break;
              }
            }
            None => break,
          }
        }
        event = self.input.recv(), if self.input_open => {
          match event {
            Some(event) => self.handle_input_event(event).await?,
            None => self.input_open = false,
          }
        }
        _ = sigint.recv() => {
          self.shutdown().await;
          break;
        }
        _ = sigterm.recv() => {
          self.shutdown().await;
          break;
        }
        _ = ticker.tick() => ticked = true,
      }

      let changed = self.process_mode().await?;
      let flushed = self.flush_pending_lines().await?;
      self.process_cancel().await?;
      self.maybe_predict().await?;
      let wants_redraw = !ticked
        || changed
        || flushed
        || self.tui.is_animating()
        || pending_redraw;
      if wants_redraw {
        if self.last_redraw.elapsed() >= MIN_REDRAW_INTERVAL {
          self.redraw();
          pending_redraw = false;
        } else {
          pending_redraw = true;
        }
      }

      if self.exiting || !self.tui.is_running() {
        break;
      }
    }

    return Ok(());
  }

  async fn handle_input_event(&mut self, event: Event) -> Result<()> {
    let Some(input) = self.tui.handle_event(event).await else {
      return Ok(());
    };
    self.tui.clear_suggestion();
    self.prediction_pending = false;
    self.predict_after_turn = false;
    self.handle_line(&input).await?;
    return Ok(());
  }

  async fn handle_line(&mut self, line: &str) -> Result<()> {
    let command = match Command::parse(line) {
      Ok(command) => command,
      Err(e) => {
        self.tui.add_error(format!("Error: {e}"));
        return Ok(());
      }
    };

    let queueable = match command {
      None => true,
      Some(Command::Compact | Command::Review) => true,
      Some(_) => false,
    };
    if self.client.state().creating_session
      || (queueable
        && (self.client.state().active_turn().is_some()
          || self.client.state().is_pending()))
    {
      self.pending_lines.push_back(line.to_string());
      self.refresh_queue_display();
      return Ok(());
    }

    return match command {
      Some(command) => self.run_command(command).await,
      None => self.send_prompt(line).await,
    };
  }

  async fn send_prompt(&mut self, text: &str) -> Result<()> {
    self.client.send_prompt(text.to_string()).await?;
    self.tui.push_history(text.to_string());
    return Ok(());
  }

  async fn run_command(&mut self, command: Command) -> Result<()> {
    match command {
      Command::Exit => {
        self.shutdown().await;
        self.exiting = true;
      }
      Command::New => {
        self.client.create_session(None, None).await?;
      }
      Command::Sessions => {
        let sessions = self.client.sessions().await?;
        self.open_sessions(sessions);
      }
      Command::Personas => {
        let personas = self.client.personas().await?;
        let current = self.current_persona.clone();
        self.open_personas(personas, current);
      }
      Command::Models => {
        self.list_models(Capability::Chat).await?;
      }
      Command::ImageModels => {
        self.list_models(Capability::ImageGeneration).await?;
      }
      Command::TtsModels => {
        self.list_models(Capability::Tts).await?;
      }
      Command::Compact => {
        self.client.compact().await?;
      }
      Command::Review => {
        self.review_session().await?;
      }
      Command::Help => {
        let session_id = self.client.state().visible_session();
        let commands = self.client.commands(session_id).await?;
        self.tui.open_help_popup(commands);
      }
    }
    return Ok(());
  }

  async fn review_session(&mut self) -> Result<()> {
    match self.client.state().visible_session() {
      Some(session_id) => {
        self.client.review(session_id).await?;
      }
      None => {
        let request_id = self.client.create_session(None, None).await?;
        self.pending_review_request = Some(request_id);
      }
    }
    return Ok(());
  }

  async fn handle_server_event(&mut self, event: ServerEvent) -> Result<bool> {
    match event {
      ServerEvent::Connected { .. } => {}
      ServerEvent::SessionCreated {
        request_id,
        session,
      } => {
        self.current_persona = Some(session.persona.clone());
        self.current_model.clone_from(&session.model);
        self.current_image_model.clone_from(&session.image_model);
        self.current_tts_model.clone_from(&session.tts_model);
        if self.pending_review_request == Some(request_id) {
          self.pending_review_request = None;
          if let Err(error) = self.client.review(session.summary.id).await {
            self.tui.add_error(format!("Error: {error}"));
          }
        }
        self.show_session(&session);
      }
      ServerEvent::SessionLoaded { session, .. } => {
        self.current_persona = Some(session.persona.clone());
        self.current_model.clone_from(&session.model);
        self.current_image_model.clone_from(&session.image_model);
        self.current_tts_model.clone_from(&session.tts_model);
        self.show_session(&session);
      }
      ServerEvent::SessionsListed { sessions, .. } => {
        self.open_sessions(sessions);
      }
      ServerEvent::SessionStatusChanged { session_id, status } => {
        self.tui.update_session_status(session_id, status);
      }
      ServerEvent::PersonasListed {
        personas, current, ..
      } => {
        self.open_personas(personas, current);
      }
      ServerEvent::ModelsListed {
        capability,
        models,
        current,
        ..
      } => {
        if let Some(model) = &current {
          match capability {
            Capability::Chat => self.current_model = Some(model.clone()),
            Capability::ImageGeneration => {
              self.current_image_model = Some(model.clone());
            }
            Capability::Tts => self.current_tts_model = Some(model.clone()),
          }
        }
        self.open_models(capability, models, current);
      }
      ServerEvent::PersonaUpdated { persona, .. } => {
        self.current_persona = Some(persona.clone());
        self.tui.set_persona(&persona);
      }
      ServerEvent::ModelUpdated {
        capability, model, ..
      } => match capability {
        Capability::Chat => {
          self.tui.set_model(&model.label());
          self.current_model = Some(model);
        }
        Capability::ImageGeneration => {
          self.tui.set_image_model(&model.label());
          self.current_image_model = Some(model);
        }
        Capability::Tts => {
          self.tui.set_tts_model(&model.label());
          self.current_tts_model = Some(model);
        }
      },
      ServerEvent::CommandCatalog { commands, .. } => {
        self.tui.open_help_popup(commands);
      }
      ServerEvent::PromptHistoryListed { .. } => {}
      ServerEvent::UserMessage {
        correlation,
        content,
        ..
      } => {
        self.tui.clear_suggestion();
        self.tui.add_message(content);
        self.tui.touch_session(correlation.session_id);
        self.prediction_pending = false;
        self.predict_after_turn = false;
      }
      ServerEvent::TurnStarted { started_at, .. } => {
        self.prediction_pending = false;
        self.predict_after_turn = false;
        self.tui.set_processing(true);
        self.tui.start_working(started_at);
      }
      ServerEvent::Token {
        text,
        reasoning,
        subagent,
        ..
      } => {
        if let Some(subagent) = subagent {
          self
            .tui
            .add_subagent_token(&subagent.tool_call_id, &text, reasoning);
        } else {
          self.tui.clear_retrying();
          if reasoning {
            self.tui.ensure_reasoning_line();
          } else {
            self.tui.ensure_content_line();
          }
          self.tui.append_to_last_message(&text);
        }
      }
      ServerEvent::ToolCall {
        id,
        name,
        arguments,
        preview,
        subagent,
        ..
      } => {
        if let Some(subagent) = subagent {
          self.tui.add_subagent_tool_call(
            &subagent.tool_call_id,
            id,
            name,
            arguments,
            preview,
          );
        } else {
          self.tui.clear_retrying();
          self.tui.add_tool_call(id, name, arguments, preview);
        }
      }
      ServerEvent::ToolProgress {
        id,
        message,
        subagent,
        ..
      } => {
        let depth = if subagent.is_some() { 1 } else { 0 };
        self.tui.set_tool_progress(depth, &id, message);
      }
      ServerEvent::ToolApprovalRequest { .. } => {}
      ServerEvent::ToolApprovalResult { .. } => {}
      ServerEvent::ToolResult {
        id,
        result,
        error,
        subagent,
        ..
      } => {
        if let Some(subagent) = subagent {
          self.tui.add_subagent_tool_result(
            &subagent.tool_call_id,
            id,
            result,
            error,
          );
        } else {
          self.tui.add_tool_result(id, result, error);
        }
      }
      ServerEvent::Usage {
        usage,
        context_window,
        ..
      } => {
        self.tui.set_usage(usage, context_window);
      }
      ServerEvent::Subagents { delta, .. } => {
        self.tui.update_subagents(delta);
      }
      ServerEvent::Compacted { summary, .. } => {
        self.tui.add_summary(summary);
      }
      ServerEvent::Prediction { text, .. } => {
        if self.prediction_pending {
          self.prediction_pending = false;
          if self.client.state().active_turn().is_none()
            && !self.client.state().is_pending()
            && matches!(self.mode, Mode::Idle)
            && self.tui.input_is_empty()
            && !self.tui.has_suggestion()
          {
            self.tui.set_suggestion(text);
          }
        }
      }
      ServerEvent::TitleUpdated { session_id, title } => {
        self.tui.update_session_title(session_id, title);
      }
      ServerEvent::QueueUpdated { .. } => {
        self.refresh_queue_display();
      }
      ServerEvent::TurnFinished {
        correlation,
        outcome,
        duration_seconds,
      } => {
        self.tui.set_processing(false);
        self.tui.finish_reasoning();
        self.tui.finish_working(duration_seconds);
        self.tui.reset_subagents();
        self.tui.touch_session(correlation.session_id);
        self.predict_after_turn =
          matches!(outcome, TurnOutcome::Completed { .. });
        if let Mode::Approval {
          session_id,
          turn_id,
          ..
        } = &self.mode
          && *session_id == correlation.session_id
          && *turn_id == correlation.turn_id
        {
          self.tui.close_confirm_popup();
          self.mode = Mode::Idle;
        }
      }
      ServerEvent::Retrying {
        attempt,
        max_attempts,
        delay_seconds,
        subagent,
        ..
      } => {
        if let Some(subagent) = subagent {
          self.tui.add_subagent_retry(
            &subagent.tool_call_id,
            attempt,
            max_attempts,
            delay_seconds,
          );
        } else {
          self.tui.set_retrying(attempt, max_attempts, delay_seconds);
        }
      }
      ServerEvent::Error {
        request_id,
        message,
        ..
      } => {
        if self.pending_review_request == request_id {
          self.pending_review_request = None;
        }
        self.tui.clear_retrying();
        self.tui.add_error(format!("Error: {message}"));
      }
      ServerEvent::SessionStopped { .. } => {
        self.pending_review_request = None;
        self.prediction_pending = false;
        self.tui.set_processing(false);
        self.tui.finish_reasoning();
        self.tui.clear_working();
        self.tui.reset_subagents();
        self.refresh_queue_display();
        if let Mode::Approval { .. } = self.mode {
          self.tui.close_confirm_popup();
          self.mode = Mode::Idle;
        }
      }
      ServerEvent::Exited => {
        self.exiting = true;
        return Ok(true);
      }
    }
    self.flush_pending_lines().await?;
    return Ok(false);
  }

  async fn process_mode(&mut self) -> Result<bool> {
    let mut changed = false;
    if matches!(self.mode, Mode::Idle) && self.tui.sessions_popup_open() {
      changed = true;
      self.mode = Mode::Sessions;
    }

    if matches!(self.mode, Mode::Sessions) && !self.tui.sessions_popup_open() {
      changed = true;
      self.mode = Mode::Idle;
      if let Some(session_id) = self.tui.get_selected_session() {
        self.client.load_session(session_id).await?;
      }
    } else if matches!(self.mode, Mode::Personas)
      && !self.tui.personas_popup_open()
    {
      changed = true;
      self.mode = Mode::Idle;
      if let Some(name) = self.tui.get_selected_persona() {
        let session_id = self.client.state().visible_session();
        self.client.set_persona_for(session_id, name).await?;
      }
    } else if matches!(self.mode, Mode::Models { .. })
      && !self.tui.models_popup_open()
    {
      changed = true;
      let Mode::Models { capability } =
        std::mem::replace(&mut self.mode, Mode::Idle)
      else {
        unreachable!();
      };
      if let Some(model) = self.tui.get_selected_model() {
        let session_id = self.client.state().visible_session();
        self
          .client
          .set_model_for(session_id, capability, model)
          .await?;
      }
    } else if matches!(self.mode, Mode::Approval { .. })
      && !self.tui.confirm_popup_open()
    {
      changed = true;
      let Mode::Approval {
        session_id,
        turn_id,
        tool_call_id,
      } = std::mem::replace(&mut self.mode, Mode::Idle)
      else {
        unreachable!();
      };
      let approved = self.tui.get_confirmation();
      self
        .client
        .approve_tool(session_id, turn_id, tool_call_id, approved)
        .await?;
    }

    changed |= self.open_next_approval();
    return Ok(changed);
  }

  async fn process_cancel(&mut self) -> Result<()> {
    if !self.tui.take_cancel_request() {
      return Ok(());
    }
    let Some(turn_id) = self.client.state().active_turn() else {
      return Ok(());
    };
    self.client.cancel(Some(turn_id)).await?;
    return Ok(());
  }

  async fn maybe_predict(&mut self) -> Result<()> {
    if !self.predict_enabled
      || !self.predict_after_turn
      || self.prediction_pending
      || self.client.state().active_turn().is_some()
      || self.client.state().is_pending()
      || self.has_queued_messages()
      || !matches!(self.mode, Mode::Idle)
      || !self.tui.input_is_empty()
      || self.tui.has_suggestion()
    {
      return Ok(());
    }
    let Some(session_id) = self.client.state().visible_session() else {
      return Ok(());
    };
    self.predict_after_turn = false;
    self.prediction_pending = true;
    self.client.predict(session_id).await?;
    return Ok(());
  }

  async fn flush_pending_lines(&mut self) -> Result<bool> {
    let mut flushed = false;
    while !self.client.state().creating_session
      && !self.client.state().is_pending()
      && !self.exiting
      && self.client.state().active_turn().is_none()
      && matches!(self.mode, Mode::Idle)
    {
      let Some(line) = self.pending_lines.pop_front() else {
        break;
      };
      flushed = true;
      self.refresh_queue_display();
      self.handle_line(&line).await?;
    }
    return Ok(flushed);
  }

  fn show_session(&mut self, session: &SessionView) {
    self.tui.set_persona(&session.persona);
    if let Some(model) = &session.model {
      self.tui.set_model(&model.label());
    }
    if let Some(image_model) = &session.image_model {
      self.tui.set_image_model(&image_model.label());
    } else {
      self.tui.set_image_model("");
    }
    if let Some(tts_model) = &session.tts_model {
      self.tui.set_tts_model(&tts_model.label());
    } else {
      self.tui.set_tts_model("");
    }
    self.tui.set_processing(false);
    self.tui.reset_subagents();
    self.tui.sync_session(&session.summary);
    self.tui.update_messages(Some(&session.messages));
    self.refresh_queue_display();
    self.prediction_pending = false;
    self.predict_after_turn = false;
  }

  fn refresh_queue_display(&mut self) {
    let mut messages: Vec<String> = self
      .client
      .state()
      .queued_messages()
      .iter()
      .map(|message| message.content.clone())
      .collect();
    messages.extend(self.pending_lines.iter().cloned());
    self.tui.update_queued_messages(messages);
  }

  fn has_queued_messages(&self) -> bool {
    return !self.client.state().queued_messages().is_empty()
      || !self.pending_lines.is_empty();
  }

  fn open_sessions(&mut self, sessions: Vec<SessionSummary>) {
    let active_session = self.client.state().visible_session();
    self.tui.update_sessions(sessions.clone());
    self.tui.open_sessions_popup(sessions, active_session);
    self.mode = Mode::Sessions;
  }

  fn open_personas(
    &mut self,
    personas: Vec<PersonaInfo>,
    current: Option<String>,
  ) {
    self.tui.open_personas_popup(&personas, current.as_deref());
    self.mode = Mode::Personas;
  }

  async fn list_models(&mut self, capability: Capability) -> Result<()> {
    let models = self.client.models(capability).await?;
    let current = match capability {
      Capability::Chat => self.current_model.clone(),
      Capability::ImageGeneration => self.current_image_model.clone(),
      Capability::Tts => self.current_tts_model.clone(),
    };
    self.open_models(capability, models, current);
    return Ok(());
  }

  fn open_models(
    &mut self,
    capability: Capability,
    models: Vec<Model>,
    current: Option<Model>,
  ) {
    self.tui.open_models_popup(capability, models, current);
    self.mode = Mode::Models { capability };
  }

  fn open_next_approval(&mut self) -> bool {
    if !matches!(self.mode, Mode::Idle)
      || self.tui.confirm_popup_open()
      || self.exiting
    {
      return false;
    }
    let Some(approval) = self.client.take_next_approval() else {
      return false;
    };
    self.tui.open_confirm_popup(approval.message);
    self.mode = Mode::Approval {
      session_id: approval.session_id,
      turn_id: approval.turn_id,
      tool_call_id: approval.tool_call_id,
    };
    return true;
  }

  async fn shutdown(&mut self) {
    self.tui.quit();
    let _ = self.client.disconnect().await;
  }

  fn redraw(&mut self) {
    self.terminal.draw(|frame| self.tui.draw(frame)).ok();
    self.last_redraw = Instant::now();
  }
}

fn spawn_input_task(tx: Sender<Event>) {
  std::thread::spawn(move || {
    loop {
      match event::poll(INPUT_POLL_INTERVAL) {
        Ok(true) => match event::read() {
          Ok(event) => {
            if tx.blocking_send(event).is_err() {
              break;
            }
          }
          Err(_) => break,
        },
        Ok(false) => {}
        Err(_) => break,
      }
    }
  });
}
