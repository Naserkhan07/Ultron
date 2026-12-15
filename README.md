# Ultron

A personal AI assistant that runs as its own app on your Windows PC. Talk to it or type,
choose any model, and let it work with your files, apps and browser. It asks before it acts.

![Voice Mode: the neural orb while Ultron speaks an answer](assets/readme/voice-mode.png)

## What it does

- **Voice Mode.** Hands-free: Ultron listens, answers aloud and listens again. Say "stop" or
  talk over it to interrupt. Open it from the sidebar or with `Alt+Shift+V`.
- **Dictation.** Click the microphone and your words appear in the message box while you speak.
- **Any model.** Kilo Code, OpenRouter, OpenCode, Ollama and other providers, with free models
  in a tab of their own.
- **Desktop control.** Reads Windows apps through their accessibility tree and presses buttons
  by name. It takes no screenshots.
- **Browser control.** Opens pages in a separate browser profile, reads their structure, and
  clicks, types and extracts text, links and tables.
- **Files and commands.** Finds, reads, writes and edits files, works with Word and PowerPoint
  documents, and runs PowerShell commands.
- **A team of 12 agents.** Architect, researcher, critic, guardian and others give advice on
  larger jobs. A round table asks up to three models the same question.
- **Memory.** Keeps facts you ask it to remember and uses them in later chats.
- **Smart thinking.** The model thinks first only when a question needs it, such as sums, code
  or plans. That makes simple answers faster and saves your provider's limit.

![Dictation: words appear in the message box while you talk](assets/readme/dictation.png)

## Install

There is no ready-made download yet, so you build it once. You need Windows 10 or 11 and:

- [Git](https://git-scm.com/)
- [Rust](https://rustup.rs/), with the Visual Studio C++ build tools its installer offers
- [Node.js](https://nodejs.org/) 22.12 or newer, only to build the interface
- [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/), already part of Windows 11
- Chrome or Edge, for browser control

In PowerShell:

```powershell
git clone https://github.com/Naserkhan07/Ultron.git
cd Ultron\ultron-agent\ui
npm ci
npm run build
cd ..
cargo build --release
cd launcher
cargo build --release
```

The first build takes several minutes. Then double-click **`Start Ultron.cmd`** in the `Ultron`
folder.

The last step of the agent's build needs about 2 GB of free memory. If the compiler stops there
with "could not compile" and no error in the code, close other programs and run
`cargo build --release` again; it continues where it stopped.

## First start

1. Click the model name under the message box and choose **Kilo Auto (Free Router)**. It is free
   and needs no account or API key.
2. Type a message, or open **Voice Mode** and allow the microphone.

### Use other providers

There is no settings page for this yet. While Ultron is open, run this in PowerShell with your
own key and the model you want:

```powershell
$ultron = "http://127.0.0.1:8090/api"
$key = Read-Host "Your OpenRouter key"

Invoke-RestMethod "$ultron/models/openrouter/config" -Method Put -ContentType "application/json" `
  -Body (@{ api_key = $key } | ConvertTo-Json)

Invoke-RestMethod "$ultron/models/openrouter/models" -Method Post -ContentType "application/json" `
  -Body (@{ id = "google/gemma-4-31b-it:free"; name = "Gemma 4 31B" } | ConvertTo-Json)
```

Use `opencode` or `ollama` in place of `openrouter` for those. Ollama needs no key.

## Privacy and safety

- Speech is recognised and spoken on your PC. What you say or type is sent as text to the model
  provider you chose, or stays on your PC with Ollama.
- In Voice Mode your words are sent when you pause, so turn the microphone off when you are
  talking to someone else.
- Chats, memory and settings are kept in `%USERPROFILE%\.ultron`, and API keys are encrypted.
- Ultron asks before it runs a command, clicks or types in an app or web page, or changes a file
  outside its own workspace. It refuses password and card fields in the browser.
- An approved command can do anything your Windows account can, so read it before you allow it.
- Only this PC can reach Ultron; other websites cannot call it.

## Limits

- Windows only.
- Small free models sometimes misuse tools or give no answer. If that happens, try another one.
- Providers limit free use, for example by requests per day.
- Scheduled tasks, skills and MCP connections work in the engine but have no screen yet.
- No wake word yet.

## Project layout

| Folder | Holds |
|---|---|
| `ultron-agent/src` | The agent: models, tools, approvals, memory, speech (Rust) |
| `ultron-agent/ui` | The interface (React) |
| `ultron-agent/launcher` | The app window (Rust) |
| `src`, `frontend`, `desktop`, `rust` | Open Ultron, the original Python app this project grew from |

More detail is in [ultron-agent/README.md](ultron-agent/README.md), and planned work in
[ultron-agent/ROADMAP.md](ultron-agent/ROADMAP.md).

## Licence and credits

Apache License 2.0, see [LICENSE](LICENSE). Ultron is based on Open Ultron and OpenJarvis; their
notices are in [NOTICE](NOTICE). The interface uses components from
[assistant-ui](https://github.com/assistant-ui/assistant-ui) (MIT), and desktop control uses
[agent-desktop](https://github.com/vercel-labs/agent-desktop) (Apache 2.0).
