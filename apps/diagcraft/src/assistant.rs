//! The Assistant panel (lDiagrams ui/AssistantPanel): a chat with Claude that edits the drawing
//! through the model tools.
//!
//! - The API key comes from `ANTHROPIC_API_KEY` or the system keychain; the panel asks for one
//!   and checks it before saving it.
//! - Nothing is sent while DiagCraft doesn't let AI agents use it: one app-wide choice (Tools ›
//!   Let AI Agents Use DiagCraft, or the launcher's switch), never per drawing.
//! - A turn is one undo step. While it runs the canvas, the commands and scripts leave the
//!   drawing alone; when it ends, the shapes it added or changed are selected and a banner offers
//!   Keep or Undo.

use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::choice::Segmented;
use craft::ui::contract::{Bind, Entry, LeastWidth, Props as _, Show as _, ShowContainer as _, Sizing};
use craft::ui::display::Text;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::primitives::SubmitKey;
use craft::ui::sections::Panel;
use craft::ui::text::TextField;
use diagcraft_assistant::{
    AssistantSession, Config, ErrorKind, Event, KeyringStore, MODELS, Onboarding, OnboardingEvent, OnboardingState,
    TurnEnd, UreqTransport, assistant_toolset, drawing_context,
};
use diagcraft_engine::Editor;
use diagcraft_library::Catalog;
use diagcraft_model::ShapeId;
use diagcraft_tools::{ToolSet, TurnChanges};
use egui::Ui;
use std::sync::Arc;

/// A line of the conversation as the panel shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    User(String),
    Reply(String),
    /// A thinking summary or a progress note.
    Thinking(String),
    /// A tool call: `None` while it runs.
    Tool {
        name: String,
        ok: Option<bool>,
        summary: String,
    },
    Note {
        text: String,
        tone: Tone,
    },
}

/// The panel's state, the assistant and its tools.
pub struct AssistantPanel {
    onboarding: Onboarding,
    session: AssistantSession,
    tools: ToolSet,
    /// The model of the next conversation (an index into `MODELS`).
    model: usize,
    entries: Vec<Line>,
    input: String,
    key_input: String,
    /// The last turn's changes, while the banner offers Keep or Undo.
    banner: Option<TurnChanges>,
    /// The waker is installed (needs the UI's context).
    woken: bool,
}

impl AssistantPanel {
    pub fn new(catalog: Catalog) -> Self {
        let http = Arc::new(UreqTransport::new());
        let tools = assistant_toolset(Arc::new(catalog));
        let session = AssistantSession::new(http.clone(), &tools);
        let onboarding = Onboarding::new(Box::new(KeyringStore::new()), http);
        AssistantPanel {
            onboarding,
            session,
            tools,
            model: 0,
            entries: Vec::new(),
            input: String::new(),
            key_input: String::new(),
            banner: None,
            woken: false,
        }
    }

    /// A turn is running: the drawing is the assistant's until it ends.
    pub fn busy(&self) -> bool {
        self.session.busy()
    }

    /// Stops the running turn and closes it, keeping what it did (before the drawing closes).
    pub fn abort(&mut self, editor: &mut Editor) {
        if self.session.busy() {
            let _ = self.session.abort(editor);
            self.note("Stopped: the drawing was closed", Tone::Warn);
        }
        self.banner = None;
    }

    fn note(&mut self, text: &str, tone: Tone) {
        self.entries.push(Line::Note { text: text.to_owned(), tone });
    }

    /// Runs the assistant's tool calls and takes its events; call each frame. Returns a message
    /// for the status bar when a turn ended.
    pub fn pump(&mut self, editor: &mut Editor) -> Option<String> {
        match self.onboarding.poll() {
            Some(OnboardingEvent::Validated(text)) => self.note(&text, Tone::Good),
            Some(OnboardingEvent::Failed(text)) => self.note(&text, Tone::Bad),
            None => {}
        }
        let mut status = None;
        for event in self.session.pump(editor, &self.tools) {
            if let Some(s) = self.take(editor, event) {
                status = Some(s);
            }
        }
        status
    }

    fn take(&mut self, editor: &mut Editor, event: Event) -> Option<String> {
        match event {
            Event::TextDelta(text) => match self.entries.last_mut() {
                Some(Line::Reply(reply)) => reply.push_str(&text),
                _ => self.entries.push(Line::Reply(text)),
            },
            Event::ThinkingDelta(text) => match self.entries.last_mut() {
                Some(Line::Thinking(thinking)) => thinking.push_str(&text),
                _ => self.entries.push(Line::Thinking(text)),
            },
            Event::ToolUseStarted { name, .. } => {
                self.entries.push(Line::Tool { name, ok: None, summary: String::new() });
            }
            Event::ToolFinished { name, ok, summary, .. } => {
                let running = self
                    .entries
                    .iter_mut()
                    .rev()
                    .find(|e| matches!(e, Line::Tool { name: n, ok: None, .. } if *n == name));
                match running {
                    Some(Line::Tool { ok: done, summary: s, .. }) => {
                        *done = Some(ok);
                        *s = summary;
                    }
                    _ => self.entries.push(Line::Tool { name, ok: Some(ok), summary }),
                }
            }
            Event::Fallback { from, to } => {
                self.note(&format!("{from} declined this request; {to} continues it"), Tone::Info);
            }
            Event::Error(error) => {
                self.note(&error.message, Tone::Bad);
                if error.kind == ErrorKind::Authentication {
                    self.onboarding.refresh();
                }
            }
            Event::TurnDone(end) => return Some(self.turn_done(editor, end)),
            Event::StepStarted(_) | Event::ToolCalls(_) => {}
        }
        None
    }

    fn turn_done(&mut self, editor: &mut Editor, end: TurnEnd) -> String {
        if let Some(refusal) = &end.refusal {
            self.note(&refusal.message(), Tone::Warn);
        }
        for entry in &mut self.entries {
            if let Line::Tool { ok: ok @ None, .. } = entry {
                *ok = Some(false);
            }
        }
        let u = &end.usage;
        let mut usage = format!(
            "{} in, {} out, {} from cache",
            u.input_tokens + u.cache_creation_input_tokens + u.cache_read_input_tokens,
            u.output_tokens,
            u.cache_read_input_tokens
        );
        if let Some(model) = &end.model {
            usage = format!("{model}: {usage}");
        }
        self.note(&usage, Tone::Neutral);
        let changes = end.changes;
        if !changes.committed {
            return "The assistant finished without changing the drawing".to_owned();
        }
        let page: Vec<ShapeId> = changes
            .added
            .iter()
            .chain(&changes.changed)
            .copied()
            .filter(|id| editor.page().is_some_and(|p| p.shape(*id).is_some()))
            .collect();
        editor.set_selection(&page);
        let text = format!(
            "The assistant added {}, changed {} and removed {} shape(s)",
            changes.added.len(),
            changes.changed.len(),
            changes.removed.len()
        );
        self.banner = Some(changes);
        text
    }

    fn send(&mut self, editor: &mut Editor) {
        let text = self.input.trim().to_owned();
        if text.is_empty() || self.session.busy() {
            return;
        }
        let Some(key) = self.onboarding.api_key().cloned() else {
            self.note("Enter an API key first", Tone::Warn);
            return;
        };
        if self.session.assistant.conversation().messages().is_empty() {
            let model = MODELS.get(self.model).map_or_else(|| Config::default().model, |m| m.id.to_owned());
            self.session.assistant.set_config(Config { model, ..Config::default() });
        }
        self.banner = None;
        let context = drawing_context(&self.tools, editor);
        match self.session.send(editor, &key, &text, Some(&context)) {
            Ok(()) => {
                self.entries.push(Line::User(text));
                self.input.clear();
            }
            Err(error) => self.note(&format!("Not sent: {error:?}"), Tone::Bad),
        }
    }

    fn new_chat(&mut self) {
        if self.session.busy() {
            return;
        }
        self.session.assistant.reset();
        self.entries.clear();
        self.banner = None;
    }

    /// The Assistant panel; `allowed` is the app-wide consent to AI, which the person can give
    /// here when `can_allow`. Returns true when they asked to allow it.
    pub fn panel(&mut self, ui: &mut Ui, editor: &mut Editor, allowed: bool, can_allow: bool) -> bool {
        if !self.woken {
            let ctx = ui.ctx().clone();
            self.session.set_waker(Arc::new(move || ctx.request_repaint()));
            self.woken = true;
        }
        let state = self.onboarding.state();
        let mut clicked = None;
        let mut sent = None;
        let entries = &self.entries;
        let banner = self.banner.as_ref().map(TurnChanges::count);
        let busy = self.session.busy();
        let fresh = self.session.assistant.conversation().messages().is_empty();
        let models: Vec<Entry<usize>> = MODELS
            .iter()
            .enumerate()
            .map(|(i, m)| Entry::new(i, m.label.split(' ').nth(1).unwrap_or(m.label)))
            .collect();
        let mut model = self.model;
        let input = &mut self.input;
        let key_input = &mut self.key_input;
        let note = self.onboarding.note();
        let error = self.onboarding.last_error().map(str::to_owned);
        let mut panel = Panel::new("Assistant").titled().sizing(Sizing::RoleWidth(LeastWidth::DockColumn));
        if state == OnboardingState::Chat && allowed {
            panel = panel.footer(|ui, _| {
                let _ = Stack::new().sizing(Sizing::FillWidth).show(ui, |ui, _| {
                    let field = TextField::new("Message", Bind::bound(input))
                        .lines(3)
                        .max_lines(10)
                        .submits()
                        .submit_key(SubmitKey::Enter)
                        .placeholder("Ask Claude to draw or change something")
                        .show(ui);
                    if field.submitted {
                        sent = Some(Clicked::Send);
                    }
                    let _ = Row::new().show(ui, |ui, _| {
                        if busy {
                            if Button::new("Stop").show(ui).clicked() {
                                sent = Some(Clicked::Stop);
                            }
                        } else if Button::new("Send").show(ui).clicked() {
                            sent = Some(Clicked::Send);
                        }
                        if Button::new("New Chat").enabled(!busy).show(ui).clicked() {
                            sent = Some(Clicked::NewChat);
                        }
                    });
                    if let Some(picked) = Segmented::new("Model", Bind::given(model), &models)
                        .enabled(fresh && !busy)
                        .show(ui)
                        .value()
                        .copied()
                    {
                        model = picked;
                    }
                });
            });
        }
        let _ = panel.show(ui, |ui, _| match (state, allowed) {
            (OnboardingState::Chat, true) => {
                if entries.is_empty() {
                    Text::new("Ask Claude to place symbols, connect them, tidy a page or explain the drawing. Each answer is one undo step.").show(ui);
                }
                show_entries(ui, entries);
                if let Some(count) = banner {
                    Text::new(format!("The assistant changed {count} shape(s); they are selected.")).show(ui);
                    let _ = Row::new().show(ui, |ui, _| {
                        if Button::new("Keep").show(ui).clicked() {
                            clicked = Some(Clicked::Keep);
                        }
                        if Button::new("Undo").show(ui).clicked() {
                            clicked = Some(Clicked::Undo);
                        }
                    });
                }
                Text::new(note.clone()).show(ui);
                if Button::new("Forget API Key").enabled(!busy).show(ui).clicked() {
                    clicked = Some(Clicked::ForgetKey);
                }
            }
            (OnboardingState::Chat, false) => {
                Text::new("The assistant sends the drawing's content to Anthropic's API when you ask it something. It works while DiagCraft lets AI agents use it.").show(ui);
                if !can_allow {
                    Text::new("AI agents are turned on and off in the launcher's AI agents setting.").show(ui);
                } else if Button::new("Let AI Agents Use DiagCraft").show(ui).clicked() {
                    clicked = Some(Clicked::Allow);
                }
            }
            (OnboardingState::Validating, _) => {
                Text::new("Checking the key…").show(ui);
            }
            (OnboardingState::Onboarding, _) => {
                Text::new("The assistant uses Claude through the Anthropic API. Paste an API key from console.anthropic.com (Settings, API keys); it is checked, then kept in the system keychain. ANTHROPIC_API_KEY also works.").show(ui);
                let _ = TextField::new("API key", Bind::bound(key_input)).masked().placeholder("sk-ant-…").show(ui);
                if Button::new("Save Key").enabled(!key_input.trim().is_empty()).show(ui).clicked() {
                    clicked = Some(Clicked::SaveKey);
                }
                if let Some(error) = &error {
                    Text::new(error.clone()).tone(Tone::Bad).show(ui);
                }
            }
        });
        self.model = model;
        if clicked == Some(Clicked::Allow) {
            return true;
        }
        self.act(clicked.or(sent), editor);
        false
    }

    fn act(&mut self, clicked: Option<Clicked>, editor: &mut Editor) {
        match clicked {
            Some(Clicked::Send) => self.send(editor),
            Some(Clicked::Stop) => self.session.cancel(),
            Some(Clicked::NewChat) => self.new_chat(),
            Some(Clicked::Keep) => self.banner = None,
            Some(Clicked::Undo) => {
                self.banner = None;
                editor.undo();
                self.note("Undone", Tone::Neutral);
            }
            // the app gives the app-wide consent (`panel` returns it)
            Some(Clicked::Allow) => {}
            Some(Clicked::SaveKey) => {
                let key = std::mem::take(&mut self.key_input);
                if !self.onboarding.submit_key(key.trim()) {
                    self.note("That does not look like an API key", Tone::Bad);
                }
            }
            Some(Clicked::ForgetKey) => {
                if let Err(error) = self.onboarding.remove_stored_key() {
                    self.note(&error, Tone::Bad);
                }
                self.onboarding.refresh();
            }
            None => {}
        }
    }
}

fn show_entries(ui: &mut Ui, entries: &[Line]) {
    for entry in entries {
        match entry {
            Line::User(text) => {
                let _ = Text::new(format!("You: {text}")).tone(Tone::Accent).show(ui);
            }
            Line::Reply(text) => {
                let _ = Text::new(text.clone()).show(ui);
            }
            Line::Thinking(text) => {
                let _ = Text::new(text.clone()).tone(Tone::Info).show(ui);
            }
            Line::Tool { name, ok, summary } => {
                let (mark, tone) = match ok {
                    None => ("…", Tone::Info),
                    Some(true) => ("done", Tone::Good),
                    Some(false) => ("failed", Tone::Bad),
                };
                let text =
                    if summary.is_empty() { format!("{name}: {mark}") } else { format!("{name}: {mark}: {summary}") };
                let _ = Text::new(text).tone(tone).show(ui);
            }
            Line::Note { text, tone } => {
                let _ = Text::new(text.clone()).tone(*tone).show(ui);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clicked {
    Send,
    Stop,
    NewChat,
    Keep,
    Undo,
    Allow,
    SaveKey,
    ForgetKey,
}
