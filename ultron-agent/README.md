# Ultron (Rust)

The agent behind Ultron. It began as a Rust rewrite of the QwenPaw server core and needs
no Python.

## Run

Double-click `Start Ultron.cmd` in the folder above. The agent opens in its own window (no
browser), with every provider and model you have set up. Closing the window stops the agent,
so scheduled tasks only run while it is open. To build it first, see the main README.

The window's source is in `launcher/` (`cargo build --release` there). It draws
with WebView2, which is part of Windows, and runs `target/release/ultron-agent.exe`.
Its log is `~/.ultron/ultron.log`.

To run from source instead:

```powershell
cargo run --release -- --port 8090
```

Then open http://127.0.0.1:8090/ and pick a model in the model menu.

`cargo run --release -- --check` lists your providers without printing keys.

## Interface

`ui/` holds the interface, made with [assistant-ui](https://github.com/assistant-ui/assistant-ui)
(MIT, see `ui/LICENSE.assistant-ui`). `npm install` and `npm run build` there write it to
`console/`, which the agent serves. Node is needed only for that build.

**Thinking.** Long thinking is slow and counts against a provider's limit, so the model thinks
only when a question needs it (sums, code, plans, comparisons). The switch under the message
box turns it off completely. Models that cannot stop are told to keep it short
(`src/thinking.rs`).

**Better listening.** `models/stt` holds a small speech recogniser. A bigger one makes about half
as many mistakes with Indian English in a noisy room. To use it, unpack
[moonshine-base-en-quantized](https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-moonshine-base-en-quantized-2026-02-27.tar.bz2)
(106 MB) into `models/stt-base`, so that `models/stt-base/encoder_model.ort` exists.

**Voice.** The microphone button writes your words into the message box while you talk.
Voice Mode (sidebar, or Alt+Shift+V) is hands-free: it listens, answers aloud and listens
again. Speech is recognised and spoken on this computer; the words go to the model you chose.
The face is [visi](https://github.com/joshkim456/visi) (MIT).

## Data

| Folder | Access | Holds |
|---|---|---|
| `~/.qwenpaw` | read only | agent files (`AGENTS.md`, `SOUL.md`, `PROFILE.md`) |
| `~/.qwenpaw.secret` | read only | providers and encrypted API keys |
| `~/.ultron` | read and write | chats and selected model |
| `~/.ultron/workspace` | tools | the agent's working folder (`--workspace` to change) |

Chats made in QwenPaw are not imported.

`console/` is the built interface.

## What works

- Streaming chat with OpenAI-compatible, Claude and Gemini providers, including reasoning text
- Chat history, rename, delete, stop, and a model per chat
- Local-only access (other websites cannot call the API)
- Tools: read, list, write, edit and search files, run shell commands (PowerShell on Windows),
  search the web, read web pages and tell the time
- Long-term memory and summarising of long chats (see below)

## Approvals

These apply to messages you send, and to scheduled tasks with "tool safety"
on (see Scheduled tasks for tasks with it off).

| Action | Asks first? |
|---|---|
| Read or list inside the working folder | no |
| List files in your own user folder | no |
| Read outside the working folder, or anything on a network path | yes |
| Write or edit inside the working folder | no |
| Write or edit outside it, or on a network path | yes |
| Run any shell command | yes |
| Save a note to memory | yes |
| Search memory | no |
| Fetch a public web page | no, unless the address is long, local or not https |
| Web search | no |
| Open or look at an app, press a control, type | no |
| Press something that may send, delete, buy or sign in; close an app; Enter in a chat | yes, even with tool safety off |
| Work on a page in your own browser | no; Enter on a page with a pay button only if you asked to pay |

- An unanswered request is denied after 5 minutes, and Stop cancels it.
- Each approval covers one call. Nothing is remembered.
- The console's "Auto Mode" selector has no effect; it does not change these rules.
- File tools refuse the key folder and this app's saved chats. An approved
  shell command has no such limit: it can do anything your account can, so read
  it before approving.

## Memory and long chats

- New notes are saved to `MEMORY.md` in the working folder. QwenPaw's own
  `MEMORY.md` and `memory/` notes are read but never changed.
- Both `MEMORY.md` files are sent with every request (first 8,000 bytes each).
- When a request reaches 80% of the model's context window, older turns are
  summarised by the same model. That is one extra model call. The chat you see
  and the saved history stay complete.
- Older tool output is cut to 3,000 bytes in what the model receives.
- Search matches words, not meaning.

## Providers and models

The Models page works for OpenAI-compatible, Claude and Gemini providers: keys and addresses,
custom providers, adding and removing models, fetching a provider's model list,
and connection tests (a model test sends one very short request).

- QwenPaw's files are only read. Your changes are saved in
  `<data-dir>/providers`, and win over QwenPaw's for the fields you changed.
- New API keys are encrypted with a key in `<data-dir>/.master_key`.
- DashScope, OpenAI Responses and sign-in providers do not work yet.

Claude and Gemini use their own APIs (also for compatible services such as
MiniMax):

- A fetched model list is only a list: select the models you want to use.
- Claude's and Gemini's reasoning is not sent back between tool calls.
- On Anthropic's own API: unchanged chat history is cached, `temperature`,
  `top_p` and `top_k` are not sent (the API rejects them), and on Fable 5.1/5.2,
  Opus 5/5.5 and Sonnet 5.5 a declined request is retried on another Claude
  model (`fallbacks: "default"`), billed at that model's price.

## MCP servers

Add them on the MCP page. QwenPaw's servers appear there too; changes are saved
in `<data-dir>/mcp.json`, with header and environment values encrypted.

- Connections over stdio and streamable HTTP work. SSE and sign-in (OAuth) do not.
- Every tool call asks for approval. The "Allow" and "Deny" rules on the page
  are not saved yet.
- A stdio server is a program that runs on your computer with your permissions,
  so add only ones you trust. It starts when a chat first needs it.

## Scheduled tasks

Create them on the Cron Jobs page: send a fixed text, or ask the agent, on a
repeating schedule or once. Each task writes to its own chat, and each run
starts fresh unless you let it share the target chat.

- Tasks run only while the app is running. A repeating run that was missed is
  not made up; a one-off is, within its grace period.
- **With "tool safety" off (the default), a task acts without asking you**, as
  in QwenPaw: it can run commands, change files and use MCP tools on its own.
  Text it reads from the web could steer it, and a command can reach anything
  your account can, stored keys included. Switch tool safety on for tasks that
  read outside content. Messages you type yourself still ask.
- QwenPaw's own tasks are listed but switched off, so nothing runs twice.
- Only the console channel works, and "Save result to Inbox" does nothing yet.
- Changes and run history are saved in `<data-dir>/cron.json`.

## Desktop apps

The agent can read and operate Windows apps through
[agent-desktop](https://github.com/vercel-labs/agent-desktop) 1.4.1
(Apache-2.0, written in Rust), installed in `tools/`. It reads the list of
buttons and fields in a window, not a picture of it. Ask for example:
"open Character Map and tick Advanced view".

- Every step asks for your approval, scheduled tasks included, and the box
  names the element about to be used.
- What it reads from a window is sent to your model provider, and during a task
  on the screen also a screenshot of that window and the taskbar. The program also
  keeps recent window snapshots in `.agent-desktop` in your user folder.
- It cannot pass arguments to programs it starts, or send shortcuts the tool marks as dangerous.
- A shell command can still run the program directly, so read shell approvals,
  and remember that tasks with tool safety off do not ask for them.
- To remove it, delete `tools/agent-desktop.exe`. To keep it elsewhere, pass
  `--desktop-exe`.

## Attachments

Attach files and pictures with the paperclip (25 MB each at most).

- Claude and Gemini always get pictures. Other models get them only if marked
  as able to see images; otherwise they are only told where the file is.
- The agent reads attached text, PDF, Word, Excel and PowerPoint files without
  asking. A scanned PDF has no text to read.
- Uploads are kept in `<data-dir>/media`; deleting a chat does not delete them.

## Word, Excel and PowerPoint

`read_file` reads `.docx`, `.xlsx` and `.pptx` files. The `office` tool unpacks
and repacks them, merges split text, accepts tracked changes, and adds or cleans
up slides and adds comments, all in Rust (`src/office.rs`). With Office installed it
also has Excel recalculate formulas and PowerPoint draw slide thumbnails
(`src/office_app.rs`), with macros off; LibreOffice is not needed. The `make_skill`
tool plans, checks and installs new skills (`src/skill_maker.rs`), into
`~/.ultron/workspace/skills`. It has no batch or background mode and runs no
security scan. Still Python in the skills: file validation and the PDF skill (its
licence does not allow converting it).

## Voice

Both run on this computer; no audio is sent anywhere.

- **Microphone button:** your speech is typed into the message box. Uses
  Moonshine tiny (English), in `models/stt`.
- **Speaker button under a reply:** reads it aloud; press again to stop. Uses
  Supertonic, in `models/tts`.
- **One voice for Hindi, Hinglish and English (optional):** download
  [sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2](https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2)
  (129 MB) and put the files of the folder in it into `models/tts-3`. Ultron
  uses it from the next start. Its licence is in the archive.
- Timed on an Intel i5-8350U: 3.8 s of speech typed in 0.2 s, and a two
  sentence reply spoken in about 1 s. The models load in the background at
  start, which takes a few seconds.
- The engine is [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) 2.0.4,
  built into the program. To use other model folders, pass `--speech-dir`.

## Web

- Web search sends the search words to AnySearch (api.anysearch.com), the free
  service QwenPaw uses by default, without an account or key.
- Fetching a page asks first, because an address can carry data out. A redirect
  to another site is reported, not followed.

## Skills

Skills that are on are listed to the model, which reads a skill's `SKILL.md`
when a task calls for it. Reading inside those folders needs no approval;
running a skill's scripts does, like any command.

- QwenPaw's skills are used where they are. Add your own as
  `<workspace>/skills/<name>/SKILL.md`.
- Turning skills on or off is saved in `<data-dir>/skills.json`; QwenPaw's
  settings are not changed.
- Skills that need tools this app lacks (browser, scheduling, messaging,
  other agents) start off.

## Speed

Provider files are kept in memory, and the connection to the selected model's
provider is opened when the chat page loads (no key or chat content is sent).
Most of the wait for a reply is the model itself.

## Not ported yet

In rough order of usefulness:

1. Tools that send media back, agent-to-agent tools
2. Creating and installing skills, meaning-based memory search
3. The Inbox, the heartbeat check-in and other settings pages
4. Old `.doc`, `.xls` and `.ppt` files
5. Multiple agents, MCP sign-in and access rules
6. Messaging channels, plugins, sandbox, CLI
7. FreeLLMAPI gateway

Console pages for these show errors or stay empty.
