//! One assistant turn: request, stream, apply, run the tools, repeat until the model stops. The
//! loop knows nothing about threads or the editor: tool calls go to an executor closure (the UI
//! thread through a channel in [`crate::Assistant`], the editor directly in
//! [`crate::HeadlessAssistant`]) and progress goes out as [`Event`]s.

use crate::conversation::{Calls, Conversation, Response, StopReason, ToolOutcome, ToolUse, TurnEnd, max_steps_error};
use crate::credentials::ApiKey;
use crate::error::{AssistantError, ErrorKind};
use crate::request::Config;
use crate::stream::{Accumulator, Step, stream_message};
use crate::transport::Transport;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Progress of a turn, for the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Request number `n` of the turn starts (1 = the user's message, then one per tool round).
    StepStarted(u32),
    /// Assistant text, streamed.
    TextDelta(String),
    /// A thinking summary or a progress note between tool calls, streamed.
    ThinkingDelta(String),
    /// A tool call began streaming (its input follows).
    ToolUseStarted { id: String, name: String },
    /// A server-side fallback: `from` declined, `to` continues the response.
    Fallback { from: String, to: String },
    /// Run these against the editor and answer with [`crate::Assistant::submit_tool_results`]
    /// (one [`ToolOutcome`] per call; [`crate::run_tool_calls`] does it). Calls with invalid input
    /// never get here: they are answered with an error and reported as [`Event::ToolFinished`].
    ToolCalls(Vec<ToolUse>),
    /// A tool call was answered.
    ToolFinished { id: String, name: String, ok: bool, summary: String },
    /// The turn failed or a tool call was cut off; [`Event::TurnDone`] follows.
    Error(AssistantError),
    /// The turn is over; the assistant accepts a new message.
    TurnDone(TurnEnd),
}

/// Runs tool calls; `None` when the turn was stopped meanwhile.
pub(crate) type Executor<'a> = dyn FnMut(Vec<ToolUse>) -> Option<Vec<ToolOutcome>> + 'a;

/// What a turn runs with.
pub(crate) struct Env<'a> {
    pub http: &'a dyn Transport,
    pub key: &'a ApiKey,
    pub config: &'a Config,
    pub tools: &'a [Value],
    pub cancel: &'a AtomicBool,
}

/// How many `pause_turn` responses are resumed in a row.
const MAX_RESUMES: u32 = 5;

fn step_event(step: Step) -> Option<Event> {
    match step {
        Step::Text(t) if !t.is_empty() => Some(Event::TextDelta(t)),
        Step::Thinking(t) if !t.is_empty() => Some(Event::ThinkingDelta(t)),
        Step::ToolUseStarted { id, name } => Some(Event::ToolUseStarted { id, name }),
        Step::Fallback { from, to } => Some(Event::Fallback { from, to }),
        _ => None,
    }
}

/// Sleeps `d` unless `cancel` is set meanwhile; false when cancelled.
fn wait(d: Duration, cancel: &AtomicBool) -> bool {
    let until = Instant::now() + d;
    while Instant::now() < until {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20).min(until.saturating_duration_since(Instant::now())));
    }
    !cancel.load(Ordering::Relaxed)
}

/// One request with retries: a retryable failure before anything streamed is sent again after
/// a growing delay.
fn request(env: &Env<'_>, body: &Value, emit: &mut dyn FnMut(Event)) -> Result<Accumulator, AssistantError> {
    let http_request = env.config.http_request(env.key, body);
    let mut attempt = 0;
    loop {
        let mut streamed = false;
        let result = stream_message(env.http, &http_request, env.cancel, &mut |step| {
            if let Some(e) = step_event(step) {
                streamed = true;
                emit(e);
            }
        });
        match result {
            Err(e) if e.retryable() && !streamed && attempt < env.config.max_retries => {
                log::info!("assistant: request failed ({:?} {}), retrying", e.kind, e.status);
                if !wait(env.config.retry_delay * 2u32.pow(attempt), env.cancel) {
                    return Err(AssistantError::new(ErrorKind::Cancelled, "stopped"));
                }
                attempt += 1;
            }
            other => return other.map_err(|e| e.redacted(env.key)),
        }
    }
}

/// Runs the tool loop on `conv` (whose last message is the user's) until the model stops, the
/// user stops it or a request fails.
pub(crate) fn run(
    env: &Env<'_>,
    conv: &mut Conversation,
    emit: &mut dyn FnMut(Event),
    exec: &mut Executor<'_>,
) -> TurnEnd {
    let mut end = TurnEnd::default();
    let mut step = 0;
    let mut resumes = 0;
    loop {
        // Here the history is complete (every tool call answered): a stop leaves it consistent.
        if env.cancel.load(Ordering::Relaxed) {
            return finish(end, StopReason::Stopped);
        }
        if step >= env.config.max_steps {
            emit(Event::Error(max_steps_error(step)));
            return finish(end, StopReason::MaxSteps);
        }
        step += 1;
        emit(Event::StepStarted(step));
        log::debug!("assistant: request {step} ({}, {} messages)", env.config.model, conv.messages().len());
        let body = env.config.body(env.tools, conv.messages());
        let acc = match request(env, &body, emit) {
            Ok(acc) => acc,
            Err(e) if e.kind == ErrorKind::Cancelled => return finish(end, StopReason::Stopped),
            Err(e) => {
                emit(Event::Error(e));
                return finish(end, StopReason::Error);
            }
        };
        end.usage.add(&acc.usage());
        end.model = acc.model().map(str::to_owned);
        end.fallback_served |= acc.fallback_served();
        match conv.apply(&acc, env.tools) {
            Response::Refusal(r) => {
                end.refusal = Some(r);
                return finish(end, StopReason::Refusal);
            }
            Response::Done(stop) => return finish(end, stop),
            Response::Truncated => {
                emit(Event::Error(AssistantError::new(ErrorKind::MaxTokens, "max_tokens")));
                return finish(end, StopReason::MaxTokens);
            }
            Response::Pause => {
                resumes += 1;
                if resumes > MAX_RESUMES {
                    return finish(end, StopReason::Other("pause_turn".into()));
                }
            }
            Response::Tools(calls) => {
                resumes = 0;
                if !tool_round(env, conv, emit, exec, calls) {
                    return finish(end, StopReason::Stopped);
                }
            }
        }
    }
}

/// Answers one response's tool calls; false when the user stopped the turn meanwhile.
fn tool_round(
    env: &Env<'_>,
    conv: &mut Conversation,
    emit: &mut dyn FnMut(Event),
    exec: &mut Executor<'_>,
    calls: Calls,
) -> bool {
    let Calls { run, rejected: mut outcomes, order } = calls;
    let mut stopped = false;
    if !run.is_empty() {
        let pending = run.clone();
        let executed = if env.cancel.load(Ordering::Relaxed) {
            None
        } else {
            emit(Event::ToolCalls(run));
            exec(pending.clone())
        };
        match executed {
            Some(results) => outcomes.extend(results.into_iter().filter(|o| pending.iter().any(|c| c.id == o.id))),
            None => stopped = true,
        }
        for c in &pending {
            if !outcomes.iter().any(|o| o.id == c.id) {
                let why = if stopped { "not executed: stopped by the user" } else { "not executed" };
                outcomes.push(ToolOutcome::error(&c.id, &c.name, why));
            }
        }
    }
    for id in &order {
        if let Some(o) = outcomes.iter().find(|o| &o.id == id) {
            emit(Event::ToolFinished {
                id: o.id.clone(),
                name: o.name.clone(),
                ok: !o.is_error,
                summary: o.summary.clone(),
            });
        }
    }
    conv.push_tool_results(&order, &outcomes);
    !stopped && !env.cancel.load(Ordering::Relaxed)
}

fn finish(mut end: TurnEnd, stop: StopReason) -> TurnEnd {
    end.stop = Some(stop);
    end
}
