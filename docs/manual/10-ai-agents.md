# 10. Working with AI agents

DiagCraft can be used by an AI coding agent you already have, such as Claude Code or Codex. You
describe what you want ("draw a flowchart of the order process", "add a 10 k pull-up on the reset
line", "number the boxes from left to right") and the agent works on the open drawing with
DiagCraft's own tools: it reads pages, searches the symbol libraries, places symbols, adds and
changes shapes, connects them and exports pages.

There are two ways to work:

* **The Assistant panel** (10.2): you chat with the agent inside DiagCraft. DiagCraft starts the
  agent and talks to it over the Agent Client Protocol (ACP). **No API key is needed**: the agent
  runs on your own account and subscription, and DiagCraft never sees your credentials.
* **Attaching an agent** (10.5): you keep working in the agent's own terminal or editor, and the
  agent uses DiagCraft through the Model Context Protocol (MCP) server `diagcraft-cli mcp`.

## 10.1 Letting agents use DiagCraft

Nothing happens until you allow it. **Tools → Let AI Agents Use DiagCraft** is one switch for the
whole application: it applies to every drawing and is never asked per drawing. The Assistant panel
also offers a **Let AI Agents Use DiagCraft** button while the switch is off. Turning the switch
off stops a running agent and closes the connection for attached agents.

While agents may connect, the status bar shows `Agents: on, port N`.

## 10.2 The Assistant panel

Open it with **View → Assistant** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>A</kbd>).

### Choosing and connecting an agent

DiagCraft looks for installed agents. The **Agent** list offers the ones it found:

| Agent | How to make it available |
|---|---|
| Claude Code | `npm install -g @agentclientprotocol/claude-agent-acp` |
| Codex | `npm install -g @agentclientprotocol/codex-acp` |
| Gemini CLI | `npm install -g @google/gemini-cli` |
| OpenCode | `npm install -g opencode-ai` |
| GitHub Copilot CLI | `npm install -g @github/copilot` |
| Qwen Code | `npm install -g @qwen-code/qwen-code` |
| Mistral Vibe | `uv tool install mistral-vibe` |
| Google Antigravity, goose | install them as their makers describe |
| Custom Agent | any other ACP agent: enter its command line under *Settings → Custom Agent Command* |
| Claude API (your API key) | calls the Anthropic API directly with your own key (10.4) |

If no agent is found, the panel shows the install commands with a **Copy** button. Install an
agent, sign in to it once in a terminal, then press **Refresh**.

Press **Connect** to start the agent (**Disconnect** stops it, **Retry** tries again after a
failure). If the agent needs you to sign in, the panel says so and shows the agent's own sign-in
command or a **Sign In** button; DiagCraft never sees your account. Agents that offer them add
**Mode** and **Model** lists and other options of their own.

### Chatting

Type in the **Message** field and press <kbd>Enter</kbd> or **Send**. The conversation shows your
messages, the agent's replies, its reasoning in italics, one line per tool it uses, and its
**Plan** as a checklist when it makes one. **Stop** interrupts the agent. **New Chat** starts a
fresh conversation. **Copy Chat** copies the whole conversation as Markdown.

While the agent is working, the canvas is locked: you can scroll and zoom, but commands that would
change the drawing and scripts wait until the agent has finished.

### Questions and approvals

* When a tool call needs your permission, the chat asks *Allow the agent to: …?* with **Allow**,
  **Always Allow** (for that tool, for this agent) and **Deny**.
* When the agent asks you something, the chat shows *The agent asks: …* with the agent's choices and
  **Cancel**.

### Settings

**Settings** in the panel opens the *Agent Chat Settings*. They apply to the whole application.

| Setting | Meaning |
|---|---|
| **Permissions** | **Ask Every Time**: every change waits for your Allow. **Allow Edits** (default): changes to the drawing run at once; writing files and undoing work from before your message ask first. **Allow Everything**: nothing asks. Tools that only look at the drawing or select shapes always run at once. |
| **Send a Picture of the Page** | also sends an image of the current page with each message (off by default) |
| **Agent Chat On** | turns the Assistant on or off |
| **Custom Agent Command** | the command line of another ACP agent (program and arguments) |

## 10.3 Reviewing what the agent did

Each message you send is **one undo step**, however many changes the agent makes while answering
it. When the answer is complete:

* the shapes the agent added or changed are selected;
* on the canvas, **added shapes are outlined green and dashed, changed shapes orange and dashed**;
* a banner says *The agent changed N shape(s); they are selected.* with **Keep** and **Undo**.

**Keep** accepts the changes and removes the marks. **Undo** takes back everything the message
changed. *Edit → Undo* does the same later.

### Plan mode

Agents with a plan mode (for example Claude Code) first write a plan instead of changing anything.
In plan mode the agent may only write its plan file, which DiagCraft keeps in its own working
folder, never in your projects; any other file write is declined. The plan is shown in the chat
under **Plan to Approve**, and you approve or reject it with the options the agent offers.

### What the agent can reach

The agent starts in an empty working folder of DiagCraft's own, so its own file tools see none of
your files. DiagCraft asks it to work through the DiagCraft tools only.

## 10.4 Using an API key instead

The agent **Claude API (your API key)** calls the Anthropic API directly. It uses the
`ANTHROPIC_API_KEY` environment variable, or a key you enter in the panel's **API Key** field and
store with **Save Key** in the system keychain. **Forget API Key** removes it from the keychain.
Usage is billed to that key.

## 10.5 Attaching an agent over MCP {#attaching-over-mcp}

Any agent or tool that supports MCP servers can use DiagCraft. Register `diagcraft-cli mcp` as a
stdio MCP server. For Claude Code, for example:

```text
claude mcp add diagcraft -- diagcraft-cli mcp
```

Other agents take the same command in their MCP configuration. Use the full path of
`diagcraft-cli` if it is not on your search path.

**When DiagCraft is open and agents are allowed** (10.1), every tool call goes to the open window
and works on the drawing you see. Each call that changes the drawing is one undo step, labelled
`Agent: …` in the undo history.

**When DiagCraft is closed**, the *when the app is closed* setting decides: start DiagCraft
(`launch`, the default), work on a drawing without a window (`headless`), or report an error
(`error`). The `--when-closed` option overrides it for one server.

**When agents are not allowed**, or with `--headless`, the server works on a drawing without a
window, and the folders it may read and write must be given:

```text
diagcraft-cli mcp --open plan.diagcraft --automation-read-root C:\work --automation-write-root C:\work\out
```

| Option | Meaning |
|---|---|
| `--open <drawing>` | the drawing to work on without a window |
| `--automation-read-root <dir>` | a folder the tools may read (repeatable) |
| `--automation-write-root <dir>` | a folder the tools may write, for example for exports (repeatable) |
| `--when-closed launch\|headless\|error` | what to do when DiagCraft is closed |
| `--headless` | never use the open window |

### The tools

| Tool | What it does |
|---|---|
| `list_pages` | the pages of the drawing |
| `describe_page` | the shapes, connectors and text of a page (optionally cells and pin positions) |
| `get_shape` | one shape in detail |
| `get_selection` | the selected shapes |
| `search_symbols` | searches the symbol libraries |
| `screenshot_page` | a picture of a page, so the agent can check the layout |
| `place_symbol` | places a library symbol, with designator, value and rotation |
| `add_shape` | adds a rectangle, ellipse, diamond, text or waveform |
| `update_shape` | changes text, position, size, rotation, designator or value |
| `connect` | connects two shapes or pins |
| `delete_shapes` | deletes shapes |
| `add_page` | adds a page |
| `set_selection` | selects shapes, to show you something |
| `export` | exports pages as PDF, SVG or PNG (in the Assistant, writing a file asks first unless you allow everything; without a window, only into the write folders) |
| `undo`, `redo` | undo and redo |

A further tool tells the agent which folders it may read and write.

## 10.6 Agent settings file

The choices above are stored in `agents.json` in the settings folder
([11.4](11-reference.md#file-locations)):

| Key | Meaning | Default |
|---|---|---|
| `letAgentsUseDiagCraft` | *Let AI Agents Use DiagCraft* | `false` |
| `allowAgentControl` | when `false`, agents are refused even if allowed above | `true` |
| `controlPort` | the local port the window listens on; `0` picks a free one | `0` |
| `readRoot`, `writeRoot` | the folders used without a window; by default a folder under your Documents folder | |
| `whenAppClosed` | `launch`, `headless` or `error` | `launch` |

The Assistant panel's own settings are stored next to it, in `agent-chat.json`.
