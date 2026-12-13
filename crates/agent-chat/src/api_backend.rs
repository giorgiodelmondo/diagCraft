//! The optional second backend: DiagCraft calls the Anthropic Messages API itself with the person's
//! API key ([`diagcraft_assistant::Assistant`], streaming, the key from the system keychain or
//! `ANTHROPIC_API_KEY`), and runs the tool loop. Its tool calls go to the chat as
//! [`ToolRequest`]s ([`StartContext::tools`]), so they pass the same gate, the same per-message
//! limit and undo as one step, exactly like an ACP agent's. Not the default: an agent the person
//! already has needs no key at all.

use crate::acp::{ModelInfo, ToolStatus};
use crate::backend::{ChatBackend, ContextKind, Event, PromptPart, StartContext, ToolRequest};
use diagcraft_assistant::{
    ApiKey, Assistant, Config, ErrorKind, Event as ApiEvent, MODELS, ToolOutcome, ToolUse, Transport, TurnEnd,
};
use serde_json::Value;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// An answer to the call at an index of its round.
type Answer = (usize, ToolOutcome);

/// The tool calls of one round, while their answers come in.
struct Round {
    calls: Vec<ToolUse>,
    outcomes: Vec<Option<ToolOutcome>>,
}

/// The Messages API backend.
pub struct ApiBackend {
    assistant: Assistant,
    key: ApiKey,
    config: Config,
    tools: Sender<ToolRequest>,
    answers: (Sender<Answer>, Receiver<Answer>),
    round: Option<Round>,
    out: Vec<Event>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

fn ready(config: &Config) -> Vec<Event> {
    let available = MODELS
        .iter()
        .map(|m| ModelInfo { id: m.id.to_owned(), name: m.label.to_owned(), description: String::new() })
        .collect();
    vec![
        Event::Models { current: config.model.clone(), available },
        Event::Ready { agent: "Claude (Anthropic API)".to_owned(), images: false },
    ]
}

fn reason(end: &TurnEnd) -> String {
    match &end.refusal {
        Some(refusal) => refusal.message(),
        None => String::new(),
    }
}

impl ApiBackend {
    /// A backend over `http` with `key`; `defs` are the tools as the Messages API takes them
    /// ([`diagcraft_tools::ToolSet::anthropic_tools`]).
    pub fn start(http: Arc<dyn Transport>, key: ApiKey, defs: Vec<Value>, ctx: StartContext) -> ApiBackend {
        let mut assistant = Assistant::new(http, defs);
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::from(ctx.wake);
        assistant.set_waker(wake.clone());
        let config = Config::default();
        assistant.set_config(config.clone());
        ApiBackend {
            out: ready(&config),
            assistant,
            key,
            config,
            tools: ctx.tools,
            answers: channel(),
            round: None,
            wake,
        }
    }

    /// Hands a round of tool calls to the chat, one request each.
    fn ask_tools(&mut self, calls: Vec<ToolUse>) {
        for (i, call) in calls.iter().enumerate() {
            let tx = self.answers.0.clone();
            let wake = self.wake.clone();
            let answered = call.clone();
            let request = ToolRequest::new(call.name.clone(), call.input.clone(), move |reply| {
                let _ = tx.send((i, ToolOutcome::from_result(&answered, &reply)));
                wake();
            });
            if let Err(unsent) = self.tools.send(request) {
                unsent.0.answer(Err(diagcraft_tools::ToolError::failed("the chat is gone")));
            }
        }
        let outcomes = vec![None; calls.len()];
        self.round = Some(Round { calls, outcomes });
    }

    /// Takes the answers that came; submits the round when it is complete.
    fn collect(&mut self) {
        let Some(round) = self.round.as_mut() else {
            while self.answers.1.try_recv().is_ok() {}
            return;
        };
        while let Ok((i, outcome)) = self.answers.1.try_recv() {
            if let Some(slot) = round.outcomes.get_mut(i) {
                *slot = Some(outcome);
            }
        }
        if round.outcomes.iter().all(Option::is_some) {
            let outcomes = round.outcomes.drain(..).flatten().collect();
            round.calls.clear();
            self.round = None;
            self.assistant.submit_tool_results(outcomes);
        }
    }

    fn take(&mut self, event: ApiEvent) {
        let event = match event {
            ApiEvent::TextDelta(text) => Event::Text { thought: false, text },
            ApiEvent::ThinkingDelta(text) => Event::Text { thought: true, text },
            ApiEvent::ToolUseStarted { id, name } => Event::Tool {
                id,
                title: Some(name),
                kind: Some("other".into()),
                status: Some(ToolStatus::Pending),
                output: None,
            },
            ApiEvent::ToolFinished { id, ok, summary, .. } => Event::Tool {
                id,
                title: None,
                kind: None,
                status: Some(if ok { ToolStatus::Completed } else { ToolStatus::Failed }),
                output: (!summary.is_empty()).then_some(summary),
            },
            ApiEvent::Fallback { from, to } => {
                Event::Text { thought: true, text: format!("{from} declined this request; {to} continues it\n") }
            }
            ApiEvent::Error(error) if error.kind == ErrorKind::Authentication => {
                Event::AuthRequired { methods: Vec::new() }
            }
            ApiEvent::Error(error) => Event::Error(error.message),
            ApiEvent::TurnDone(end) => {
                self.round = None;
                Event::TurnEnded { reason: reason(&end) }
            }
            ApiEvent::ToolCalls(calls) => {
                self.ask_tools(calls);
                return;
            }
            ApiEvent::StepStarted(_) => return,
        };
        self.out.push(event);
    }
}

impl ChatBackend for ApiBackend {
    fn poll(&mut self) -> Vec<Event> {
        self.collect();
        for event in self.assistant.poll() {
            self.take(event);
        }
        std::mem::take(&mut self.out)
    }

    fn prompt(&mut self, parts: &[PromptPart]) {
        let mut text = Vec::new();
        let mut context = Vec::new();
        for part in parts {
            match part {
                PromptPart::Text(t) => text.push(t.as_str()),
                PromptPart::Context(c) => context.push(c.as_str()),
                PromptPart::Image { .. } => {}
            }
        }
        let context = (!context.is_empty()).then(|| context.join("\n"));
        if let Err(error) = self.assistant.send(&self.key, &text.join("\n"), context.as_deref()) {
            self.out.push(Event::TurnEnded { reason: "error".into() });
            self.out.push(Event::Error(format!("not sent: {error:?}")));
        }
    }

    fn cancel(&mut self) {
        self.assistant.cancel();
    }

    fn new_session(&mut self) {
        if self.assistant.busy() {
            self.assistant.cancel();
            self.out.push(Event::TurnEnded { reason: "cancelled".into() });
        }
        self.round = None;
        self.assistant.reset();
        self.assistant.set_config(self.config.clone());
        self.out.extend(ready(&self.config));
    }

    fn answer_permission(&mut self, _key: u64, _option: Option<&str>) {}

    fn set_model(&mut self, model: &str) {
        if MODELS.iter().any(|m| m.id == model) {
            model.clone_into(&mut self.config.model);
            self.assistant.set_config(self.config.clone());
            self.out.push(Event::Models { current: model.to_owned(), available: Vec::new() });
        } else {
            self.out.push(Event::ModelRejected(format!("no model {model}")));
        }
    }

    fn context_kind(&self) -> ContextKind {
        ContextKind::Full
    }

    fn shutdown(&mut self, _wait: bool) {
        self.assistant.cancel();
    }
}
