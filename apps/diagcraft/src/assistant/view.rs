//! The Assistant panel's drawing: what it shows of the chat, and the [`Action`]s the person took.

use super::{Action, AssistantPanel, Choice};
use crate::i18n::{tr, trf};
use craft::theme::TypeRole;
use craft::theme::variant::Tone as UiTone;
use craft::ui::buttons::Button;
use craft::ui::choice::{Segmented, Switch};
use craft::ui::contract::{Bind, Entry, LeastWidth, Props as _, Show as _, ShowContainer as _, Sizing};
use craft::ui::display::{Divider, Elide, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::pickers::Select;
use craft::ui::primitives::SubmitKey;
use craft::ui::sections::Panel;
use craft::ui::text::TextField;
use diagcraft_agent_chat::acp::{AuthKind, AuthMethod, PermissionOption, ToolStatus, login_command};
use diagcraft_agent_chat::markdown::{self, Block};
use diagcraft_agent_chat::settings::API_AGENT;
use diagcraft_agent_chat::{Chat, ChatSettings, Item, Policy, State, Tone};
use diagcraft_assistant::OnboardingState;
use egui::Ui;

/// The longest tool output shown under its call, in characters.
const SHOWN_OUTPUT: usize = 400;

fn tone(t: Tone) -> UiTone {
    match t {
        Tone::Info => UiTone::Info,
        Tone::Good => UiTone::Good,
        Tone::Warn => UiTone::Warn,
        Tone::Bad => UiTone::Bad,
    }
}

fn state_tone(state: State) -> UiTone {
    match state {
        State::Ready => UiTone::Good,
        State::Starting | State::Busy => UiTone::Info,
        State::NeedsAuth => UiTone::Warn,
        State::Exited | State::Failed => UiTone::Bad,
        State::Off => UiTone::Neutral,
    }
}

/// The shown name of a chat state.
fn state_label(state: State) -> &'static str {
    match state {
        State::Off => tr("Not connected"),
        State::Starting => tr("Starting…"),
        State::Ready => tr("Ready"),
        State::Busy => tr("Working…"),
        State::NeedsAuth => tr("Sign-in needed"),
        State::Exited => tr("Agent ended"),
        State::Failed => tr("Could not start"),
    }
}

/// The shown name of a permissions policy.
fn policy_label(policy: Policy) -> &'static str {
    match policy {
        Policy::Ask => tr("Ask Every Time"),
        Policy::Edits => tr("Allow Edits"),
        Policy::All => tr("Allow Everything"),
    }
}

fn button(ui: &mut Ui, label: &str, enabled: bool, action: Action, out: &mut Vec<Action>) {
    if Button::new(label.to_owned()).enabled(enabled).show(ui).clicked() {
        out.push(action);
    }
}

/// What the person is typing in the body's fields.
struct Drafts {
    key: String,
    custom: String,
}

/// The panel; the actions the person took this frame.
pub fn show(
    ui: &mut Ui,
    p: &mut AssistantPanel,
    choices: &[Choice],
    current: Option<&Choice>,
    allowed: bool,
    can_allow: bool,
) -> Vec<Action> {
    let mut out = Vec::new();
    let mut footer_out = Vec::new();
    let usable = allowed && p.settings.enabled;
    let (state, busy, connected) = (p.chat.state(), p.chat.busy(), p.chat.connected());
    let banner = p.chat.banner().map(|b| b.changes.count());
    // the footer's own state, lent to it while the body reads the rest
    let mut input = std::mem::take(&mut p.input);
    let mut show_settings = p.show_settings;
    let mut drafts = Drafts { key: std::mem::take(&mut p.key_input), custom: std::mem::take(&mut p.custom_input) };
    {
        let mut panel = Panel::new(tr("Assistant")).titled().sizing(Sizing::RoleWidth(LeastWidth::DockColumn));
        if usable {
            panel = panel.footer(|ui, _| {
                footer(ui, &mut input, &mut show_settings, Bar { state, busy, connected, banner }, &mut footer_out);
            });
        }
        let _ = panel.show(ui, |ui, _| {
            if !allowed {
                consent(ui, can_allow, &mut out);
            } else if !p.settings.enabled {
                Text::new(tr("The agent chat is turned off.")).show(ui);
                let mut on = p.settings.clone();
                on.enabled = true;
                button(ui, tr("Turn On the Agent Chat"), true, Action::Settings(on), &mut out);
            } else {
                body(ui, p, choices, current, &mut drafts, &mut out);
            }
        });
    }
    p.input = input;
    p.show_settings = show_settings;
    p.key_input = drafts.key;
    p.custom_input = drafts.custom;
    out.extend(footer_out);
    out
}

fn consent(ui: &mut Ui, can_allow: bool, out: &mut Vec<Action>) {
    Text::new(tr(
        "The Assistant talks to a coding agent you already use (Claude Code, Codex, Gemini CLI, OpenCode, …) on your own account, and lets it work on the open drawing. It works while DiagCraft lets AI agents use it.",
    ))
    .show(ui);
    if can_allow {
        button(ui, tr("Let AI Agents Use DiagCraft"), true, Action::Allow, out);
    } else {
        Text::new(tr("AI agents are turned on and off in the launcher's AI agents setting.")).show(ui);
    }
}

/// What the footer shows of the chat.
#[derive(Clone, Copy)]
struct Bar {
    state: State,
    busy: bool,
    connected: bool,
    /// The shapes the last message changed, while it waits for Keep or Undo.
    banner: Option<usize>,
}

fn footer(ui: &mut Ui, input: &mut String, show_settings: &mut bool, bar: Bar, out: &mut Vec<Action>) {
    let Bar { state, busy, connected, banner } = bar;
    let _ = Stack::new().sizing(Sizing::FillWidth).show(ui, |ui, _| {
        // the last message's Keep or Undo stays in sight whatever the conversation's scroll
        if let Some(changes) = banner {
            Text::new(trf(
                "The agent changed {changes} shape(s); they are selected.",
                &[("changes", &changes.to_string())],
            ))
            .show(ui);
            let _ = Row::new().show(ui, |ui, _| {
                button(ui, tr("Keep"), true, Action::Keep, out);
                button(ui, tr("Undo"), true, Action::Undo, out);
            });
            Divider::horizontal().show(ui);
        }
        let field = TextField::new(tr("Message"), Bind::bound(input))
            .lines(3)
            .max_lines(10)
            .submits()
            .submit_key(SubmitKey::Enter)
            .placeholder(tr("Ask the agent to draw or change something"))
            .show(ui);
        if field.submitted {
            out.push(Action::Send);
        }
        let _ = Row::new().show(ui, |ui, _| {
            if busy || state == State::Starting && connected {
                button(ui, tr("Stop"), true, Action::Stop, out);
            } else {
                button(ui, tr("Send"), connected && state == State::Ready, Action::Send, out);
            }
            button(ui, tr("New Chat"), connected && !busy, Action::NewChat, out);
        });
        let _ = Row::new().show(ui, |ui, _| {
            button(ui, tr("Copy Chat"), true, Action::CopyChat, out);
            if Button::new(if *show_settings { tr("Hide Settings") } else { tr("Settings") }).show(ui).clicked() {
                *show_settings = !*show_settings;
            }
        });
    });
}

fn body(
    ui: &mut Ui,
    p: &AssistantPanel,
    choices: &[Choice],
    current: Option<&Choice>,
    drafts: &mut Drafts,
    out: &mut Vec<Action>,
) {
    header(ui, p, choices, current, out);
    if p.show_settings {
        settings(ui, p, &mut drafts.custom, out);
    }
    let api = current.is_some_and(|c| c.id == API_AGENT);
    if p.detecting.is_some() {
        Text::new(tr("Looking for agents…")).tone(UiTone::Info).show(ui);
    } else if choices.iter().all(|c| c.id == API_AGENT) {
        install_hints(ui, p, out);
    }
    if api {
        api_key(ui, p, &mut drafts.key, out);
    }
    if p.chat.state() == State::NeedsAuth && !api {
        sign_in(ui, p.chat.auth_methods(), current.map(|c| c.argv.as_slice()).unwrap_or_default(), out);
    }
    session_controls(ui, &p.chat, out);
    if p.chat.items().is_empty() && p.chat.state() == State::Ready {
        Text::new(tr(
            "Ask the agent to place symbols, connect them, tidy a page or explain the drawing. Each message is one undo step.",
        ))
        .show(ui);
    }
    conversation(ui, &p.chat, out);
}

fn header(ui: &mut Ui, p: &AssistantPanel, choices: &[Choice], current: Option<&Choice>, out: &mut Vec<Action>) {
    let busy = p.chat.busy();
    let entries: Vec<Entry<String>> = choices.iter().map(|c| Entry::new(c.id.clone(), c.label.clone())).collect();
    let now = current.map(|c| c.id.clone()).unwrap_or_default();
    let _ = Row::new().show(ui, |ui, _| {
        let picked = Select::new(tr("Agent"), Bind::given(now.clone()), &entries).enabled(!busy).show(ui);
        if let Some(id) = picked.events.committed().cloned() {
            out.push(Action::Pick(id));
        }
    });
    let _ = Row::new().show(ui, |ui, _| {
        let running = p.chat.state().running() && p.chat.agent_id() == now;
        if running {
            button(ui, tr("Disconnect"), true, Action::Disconnect, out);
        } else {
            let word =
                if p.chat.connected() || matches!(p.chat.state(), State::Off) { tr("Connect") } else { tr("Retry") };
            button(ui, word, current.is_some() && !busy, Action::Connect, out);
        }
        button(ui, tr("Refresh"), p.detecting.is_none() && !busy, Action::Refresh, out);
    });
    let state = p.chat.state();
    let mut line = state_label(state).to_owned();
    if !p.chat.agent().is_empty() && state.running() {
        line.push_str(&format!(": {}", p.chat.agent()));
    }
    if state == State::NeedsAuth
        && let Some(status) = p.chat.auth_status()
    {
        line.push_str(&format!(" ({status})"));
    }
    let waiting = p.chat.waiting();
    if waiting > 0 {
        line.push_str(" · ");
        line.push_str(&trf("{waiting} waiting for you", &[("waiting", &waiting.to_string())]));
    }
    Text::new(line).tone(state_tone(state)).show(ui);
}

fn install_hints(ui: &mut Ui, p: &AssistantPanel, out: &mut Vec<Action>) {
    Text::new(tr("No coding agent was found. Install one, sign in to it once in a terminal, then press Refresh:"))
        .show(ui);
    for missing in p.detection.iter().flat_map(|d| &d.missing) {
        Text::new(missing.name).role(TypeRole::BodyStrong).show(ui);
        let _ = Row::new().show(ui, |ui, _| {
            Text::new(missing.install).role(TypeRole::Mono).show(ui);
            button(ui, tr("Copy"), true, Action::Copy(missing.install.to_owned()), out);
        });
    }
}

fn api_key(ui: &mut Ui, p: &AssistantPanel, key: &mut String, out: &mut Vec<Action>) {
    let Some(onboarding) = &p.onboarding else {
        Text::new(tr("Connect to check for an API key (ANTHROPIC_API_KEY or the system keychain).")).show(ui);
        return;
    };
    match onboarding.state() {
        OnboardingState::Chat => {
            Text::new(onboarding.note()).show(ui);
            button(ui, tr("Forget API Key"), !p.chat.busy(), Action::ForgetKey, out);
        }
        OnboardingState::Validating => {
            Text::new(tr("Checking the key…")).show(ui);
        }
        OnboardingState::Onboarding => {
            Text::new(tr(
                "This backend calls Claude through the Anthropic API with your key (console.anthropic.com, Settings, API keys); it is checked, then kept in the system keychain. ANTHROPIC_API_KEY also works. A coding agent you already use needs no key.",
            ))
            .show(ui);
            if let Some(error) = onboarding.last_error() {
                Text::new(error.to_owned()).tone(UiTone::Bad).show(ui);
            }
            let _ = Row::new().show(ui, |ui, _| {
                let field =
                    TextField::new(tr("API Key"), Bind::bound(key)).masked().placeholder("sk-ant-…").submits().show(ui);
                if field.submitted {
                    out.push(Action::SaveKey);
                }
                button(ui, tr("Save Key"), !key.trim().is_empty(), Action::SaveKey, out);
            });
        }
    }
}

/// The agent's own ways to sign in: a command to run, a button, or a variable to set.
fn sign_in(ui: &mut Ui, methods: &[AuthMethod], agent: &[String], out: &mut Vec<Action>) {
    Text::new(tr(
        "The agent needs you to sign in. DiagCraft never sees your account; use one of the agent's own ways:",
    ))
    .show(ui);
    for method in methods {
        let name = if method.name.is_empty() { method.id.clone() } else { method.name.clone() };
        match &method.kind {
            AuthKind::Terminal { .. } => {
                Text::new(trf("{name}: run this in a terminal, then press Retry", &[("name", &name)])).show(ui);
                let command = login_command(method, agent).unwrap_or_default();
                let _ = Row::new().show(ui, |ui, _| {
                    Text::new(command.clone()).role(TypeRole::Mono).show(ui);
                    button(ui, tr("Copy"), true, Action::Copy(command.clone()), out);
                });
            }
            AuthKind::Agent => button(
                ui,
                &trf("Sign In: {name}", &[("name", &name)]),
                true,
                Action::Authenticate(method.id.clone()),
                out,
            ),
            AuthKind::EnvVar { vars } => {
                let vars =
                    vars.iter().cloned().reduce(|a, b| trf("{a} or {b}", &[("a", &a), ("b", &b)])).unwrap_or_default();
                Text::new(trf(
                    "{name}: set {vars} in your environment, then restart DiagCraft",
                    &[("name", &name), ("vars", &vars)],
                ))
                .show(ui);
            }
        }
        if !method.description.is_empty() {
            Text::new(method.description.clone()).tone(UiTone::Info).show(ui);
        }
    }
}

fn session_controls(ui: &mut Ui, chat: &Chat, out: &mut Vec<Action>) {
    if !chat.connected() {
        return;
    }
    let busy = chat.busy();
    let (modes, mode) = chat.modes();
    if !modes.is_empty() {
        let entries: Vec<Entry<String>> = modes.iter().map(|(id, name)| Entry::new(id.clone(), name.clone())).collect();
        if let Some(m) =
            Select::new(tr("Mode"), Bind::given(mode.to_owned()), &entries).enabled(!busy).show(ui).events.committed()
        {
            out.push(Action::SetMode(m.clone()));
        }
    }
    let (models, model) = chat.models();
    if !models.is_empty() {
        let entries: Vec<Entry<String>> = models.iter().map(|m| Entry::new(m.id.clone(), m.name.clone())).collect();
        if let Some(m) =
            Select::new(tr("Model"), Bind::given(model.to_owned()), &entries).enabled(!busy).show(ui).events.committed()
        {
            out.push(Action::SetModel(m.clone()));
        }
    }
    for option in chat.config_options() {
        let entries: Vec<Entry<String>> =
            option.options.iter().map(|c| Entry::new(c.value.clone(), c.name.clone())).collect();
        let shown = Select::new(option.name.clone(), Bind::given(option.current_value.clone()), &entries)
            .enabled(!busy)
            .show(ui);
        if let Some(v) = shown.events.committed() {
            out.push(Action::SetConfig(option.id.clone(), v.clone()));
        }
    }
}

fn reply(ui: &mut Ui, text: &str) {
    for block in markdown::blocks(text) {
        match block {
            Block::Heading(level, text) => {
                let role = if level <= 2 { TypeRole::Heading } else { TypeRole::BodyStrong };
                Text::new(text).role(role).show(ui);
            }
            Block::Paragraph(text) => {
                Text::new(text).show(ui);
            }
            Block::Item { marker, depth, text } => {
                Text::new(format!("{}{marker} {text}", "    ".repeat(depth))).show(ui);
            }
            Block::Code(code) => mono(ui, &code),
            Block::Rule => {
                Divider::horizontal().show(ui);
            }
        }
    }
}

fn tool_line(ui: &mut Ui, title: &str, status: Option<ToolStatus>, output: Option<&str>) {
    let (word, t) = match status {
        Some(ToolStatus::Completed) => (tr("done"), UiTone::Good),
        Some(ToolStatus::Failed) => (tr("failed"), UiTone::Bad),
        Some(ToolStatus::Pending | ToolStatus::InProgress) | None => (tr("running…"), UiTone::Info),
    };
    let title = title.strip_prefix("mcp__diagcraft-app__").unwrap_or(title);
    Text::new(trf("Tool {title}: {word}", &[("title", title), ("word", word)]))
        .tone(t)
        .role(TypeRole::Caption)
        .show(ui);
    if let Some(output) = output.filter(|o| !o.is_empty()) {
        let mut shown: String = output.chars().take(SHOWN_OUTPUT).collect();
        if output.chars().count() > SHOWN_OUTPUT {
            shown.push('…');
        }
        mono(ui, &shown);
    }
}

/// Code or a tool's output: one row per line, cut at the panel's width (a long line, JSON say,
/// has no place to wrap and would widen the panel).
fn mono(ui: &mut Ui, text: &str) {
    for line in text.lines() {
        Text::new(line.to_owned()).role(TypeRole::Mono).elide(Elide::End).show(ui);
    }
}

fn permission(
    ui: &mut Ui,
    index: usize,
    title: &str,
    options: &[PermissionOption],
    answer: Option<&str>,
    out: &mut Vec<Action>,
) {
    Text::new(trf("The agent asks: {title}", &[("title", title)])).tone(UiTone::Warn).show(ui);
    match answer {
        Some(answer) => {
            Text::new(trf("Answered: {answer}", &[("answer", answer)])).tone(UiTone::Info).show(ui);
        }
        None => {
            let _ = Row::new().show(ui, |ui, _| {
                for option in options {
                    let name = if option.name.is_empty() { option.id.as_str() } else { option.name.as_str() };
                    button(ui, name, true, Action::Permission(index, Some(option.id.clone())), out);
                }
                button(ui, tr("Cancel"), true, Action::Permission(index, None), out);
            });
        }
    }
}

fn approval(ui: &mut Ui, id: u64, title: &str, answer: Option<bool>, out: &mut Vec<Action>) {
    Text::new(trf("Allow the agent to: {title}?", &[("title", title)])).tone(UiTone::Warn).show(ui);
    match answer {
        Some(true) => {
            Text::new(tr("Allowed")).tone(UiTone::Good).show(ui);
        }
        Some(false) => {
            Text::new(tr("Declined")).tone(UiTone::Info).show(ui);
        }
        None => {
            let _ = Row::new().show(ui, |ui, _| {
                button(ui, tr("Allow"), true, Action::Approve { id, allow: true, always: false }, out);
                button(ui, tr("Always Allow"), true, Action::Approve { id, allow: true, always: true }, out);
                button(ui, tr("Deny"), true, Action::Approve { id, allow: false, always: false }, out);
            });
        }
    }
}

fn conversation(ui: &mut Ui, chat: &Chat, out: &mut Vec<Action>) {
    for (index, item) in chat.items().iter().enumerate() {
        match item {
            Item::User(text) => {
                Text::new(tr("You")).role(TypeRole::BodyStrong).tone(UiTone::Accent).show(ui);
                Text::new(text.clone()).show(ui);
            }
            Item::Reply { text, thought: false } => reply(ui, text),
            Item::Reply { text, thought: true } => {
                Text::new(text.clone()).tone(UiTone::Info).italic().show(ui);
            }
            Item::Tool { title, status, output, .. } => tool_line(ui, title, *status, output.as_deref()),
            Item::Plan(entries) => {
                Text::new(tr("Plan")).role(TypeRole::BodyStrong).show(ui);
                for (text, status) in entries {
                    let mark = if status == "completed" { "☑" } else { "☐" };
                    Text::new(format!("{mark} {text}")).show(ui);
                }
            }
            Item::Permission { title, options, answer, plan, .. } => {
                if let Some(plan) = plan {
                    Text::new(tr("Plan to Approve")).role(TypeRole::BodyStrong).show(ui);
                    reply(ui, plan);
                }
                permission(ui, index, title, options, answer.as_deref(), out);
            }
            Item::Approval { id, title, answer, .. } => approval(ui, *id, title, *answer, out),
            Item::Notice { text, tone: t } => {
                Text::new(text.clone()).tone(tone(*t)).show(ui);
            }
        }
    }
}

fn settings(ui: &mut Ui, p: &AssistantPanel, custom: &mut String, out: &mut Vec<Action>) {
    Text::new(tr("Agent Chat Settings")).role(TypeRole::BodyStrong).show(ui);
    let s: &ChatSettings = &p.settings;
    let entries: Vec<Entry<Policy>> =
        Policy::ALL.iter().map(|policy| Entry::new(*policy, policy_label(*policy))).collect();
    if let Some(policy) = Segmented::new(tr("Permissions"), Bind::given(s.policy), &entries).show(ui).value().copied() {
        out.push(Action::Settings(ChatSettings { policy, ..s.clone() }));
    }
    let picture = Switch::new(Bind::given(s.attach_picture)).label(tr("Send a Picture of the Page")).show(ui);
    if let Some(on) = picture.events.committed().copied() {
        out.push(Action::Settings(ChatSettings { attach_picture: on, ..s.clone() }));
    }
    let enabled = Switch::new(Bind::given(s.enabled)).label(tr("Agent Chat On")).show(ui);
    if let Some(on) = enabled.events.committed().copied() {
        out.push(Action::Settings(ChatSettings { enabled: on, ..s.clone() }));
    }
    Text::new(tr("Another ACP agent: its command line (program and arguments).")).show(ui);
    let _ = Row::new().show(ui, |ui, _| {
        let field = TextField::new(tr("Custom Agent Command"), Bind::bound(custom)).submits().show(ui);
        let changed = custom.trim() != s.custom_command;
        let save = Button::new(tr("Save")).enabled(changed).show(ui).clicked();
        if changed && (save || field.submitted) {
            out.push(Action::Settings(ChatSettings { custom_command: custom.trim().to_owned(), ..s.clone() }));
        }
    });
    Divider::horizontal().show(ui);
}
