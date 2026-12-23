<p align="center">
  <img src="ultron-agent/ui/public/ultron.svg" width="72" alt="">
</p>
<h1 align="center">Ultron</h1>
<p align="center">A personal AI assistant that runs as its own app on your Windows PC.<br>
Talk to it or type, and let it work with your files, apps and browser.</p>

<p align="center">
  <img src="assets/readme/voice-mode.gif" width="640" alt="Voice Mode: Ultron holds a hand to its ear for a spoken question, thinks, then speaks the answer with its hands">
</p>
<p align="center">
  <a href="assets/readme/ultron-demo.mp4"><b>Watch the 40-second demo</b></a> (no sound) ·
  <a href="#install">Install</a> ·
  <a href="GUIDE.md">User guide</a>
</p>

## What it does

| | |
|---|---|
| **Voice Mode** | Hands-free. It listens until you have finished, answers aloud, and listens again. Say "stop" or talk over it to interrupt. |
| **Floating face** | `Ctrl+Shift+Space` from anywhere: its face floats over your other apps, so you can talk to Ultron while it works in them. |
| **Dictation** | Click the microphone and your words appear in the message box while you speak. |
| **Free models in line** | Ultron picks the model. When one is used up, the next goes on from the same point. It never uses one that costs money. |
| **Opens anything** | "Open Teams", "open my Gmail", "play Believer on YouTube", "chrome kholo". Simple requests like these run in about a second without a model, so they use none of your limit. |
| **Desktop control** | Looks at an app's buttons and fields, uses them, and checks the result. What an app does not tell Windows about (games, players, drawing programs) is read from a picture of its window on your PC: the text and the icons, each with its exact place, in about a third of a second. The picture is not sent anywhere; the model gets only the list. |
| **Screen vision** | Live screen capture (Windows Desktop Duplication): for canvases, games and video that have no readable controls, it looks at a picture of the screen or one window, and can wait for the screen to change. It asks once, until you close Ultron. |
| **Screen checks** | After every click or key press Ultron compares the screen and reads its text on your PC (Windows' offline OCR), so it knows whether the action worked without using a model. The `watch` tool waits, checking about every 1.5 seconds, for text to appear or a page to settle. Nothing leaves your PC. |
| **Safety stop** | Press **Escape twice** on your keyboard at any time and Ultron stops using the mouse and keyboard at once. Moving the mouse yourself also stops a click or drawing. The face never appears in Ultron's screenshots. |
| **Live mode** | For jobs on the screen it cannot do in one go, Ultron works live: after every step it gets the numbered controls of the front window, what changed, and a picture, then decides the next step. It asks first, ends after 10 minutes, and stops when you press Escape twice. |
| **Drawing** | "Draw a clock showing ten past ten": the model plans the picture once and a pen draws it on Ultron's board. Save it as SVG or PNG. |
| **Browser control** | Opens pages in its own browser profile, reads them, clicks, types, and pulls out text, links and tables. |
| **Files and commands** | Finds, reads, writes and edits files, works with Word and PowerPoint, and runs PowerShell. |
| **Agent team** | Type `/team` and a goal: an architect plans it, specialists do the steps with their own tools, a critic checks the result and has it repaired, and one lesson is kept if you agree. Each of the twelve has only the tools it needs, and you are asked as usual before anything risky. |
| **Memory** | Remembers what you ask it to and uses it in later chats. |
| **Optional thinking** | Models answer directly, which saves time and your provider's limit. Switch on a thinking button in the settings if you want one. |

## A closer look

**Dictation.** Words are written while you talk.

![Dictation: words appear in the message box while Ultron listens with a hand to its ear](assets/readme/dictation.gif)

| Chat | It asks before it acts |
|---|---|
| ![A table comparing Python, Rust and Go](assets/readme/chat.png) | ![Ultron waiting for Allow or Deny before running a command](assets/readme/approval.png) |
| **Start screen** | **Light theme** |
| ![The start screen with suggestions](assets/readme/home.png) | ![A plan for learning the guitar, in the light theme](assets/readme/light.png) |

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

1. Open **Settings** (the gear at the top right) and add a free key or two, such as Google Gemini or
   OpenRouter. Ultron also works without one, but the free models without an account run out sooner.
2. Type a message, or open **Voice Mode** and allow the microphone.

The [user guide](GUIDE.md) covers voice, shortcuts, free models, better speech recognition and
fixing common problems.

## Privacy and safety

- Speech is recognised and spoken on your PC. What you say or type is sent as text to the model
  providers whose free models answer. Free providers may keep or learn from it.
- In Voice Mode your words are sent when you pause, so turn the microphone off when you are
  talking to someone else.
- If you teach Ultron your voice, that recording stays on your PC in `%USERPROFILE%\.ultron\my-voice.wav`. "Turn off" deletes it.
- Chats, memory and settings are kept in `%USERPROFILE%\.ultron`, and API keys are encrypted.
- **Clicks never ask**, also not on Send, Pay, Delete or Install. The models are told to press such a button only
  when you asked for it, but a model can be wrong, so watch it when money or other people are involved.
- Opening and closing apps, moving the mouse, dragging and typing do not ask either. Ultron still asks before it runs
  another command, presses Enter where that sends something, deletes files with the keyboard, or changes a file
  outside its own workspace. One "no" stops the rest of that request.
- It never fills in passwords or card details, never types into a terminal, and cannot press its own
  Allow button. If you turn to another window while it works, it stops instead of following you.
- An approved command can do anything your Windows account can, so read it before you allow it.
- Only this PC can reach Ultron; other websites cannot call it.

## Limits

- Windows only. Speech recognition understands English; for Hindi and Hinglish install the bigger recogniser from the
  [guide](GUIDE.md#better-speech-recognition). Ultron's own voice speaks only English.
- Other people or a TV near the microphone are picked up too, unless you teach Ultron your voice, see the
  [guide](GUIDE.md#only-your-voice). It ignores others who talk alone; when somebody talks over you it can still mix up words.
- Small free models sometimes misuse tools or get things wrong. Check what matters.
- If all free models are used up, Ultron says when to ask again. More free accounts help.
- Providers limit free use, for example by requests per day.
- Scheduled tasks, skills and MCP connections work in the engine but have no screen yet.
- There is no wake word yet.

## Project layout

| Folder | Holds |
|---|---|
| `ultron-agent/src` | The agent: models, tools, approvals, memory, speech (Rust) |
| `ultron-agent/ui` | The interface (React) |
| `ultron-agent/launcher` | The app window (Rust) |
| `assets/readme` | Pictures and the demo video on this page |

Details for developers are in [ultron-agent/README.md](ultron-agent/README.md), and planned work in
[ultron-agent/ROADMAP.md](ultron-agent/ROADMAP.md).

## Licence and credits

Apache License 2.0, see [LICENSE](LICENSE). Ultron grew from Open Ultron, which is based on
OpenJarvis; their notices are in [NOTICE](NOTICE). Its face is [visi](https://github.com/joshkim456/visi) (MIT). The interface uses components from
[assistant-ui](https://github.com/assistant-ui/assistant-ui) (MIT), desktop control uses
[agent-desktop](https://github.com/vercel-labs/agent-desktop) (Apache 2.0), the way it operates
the PC follows [Freefall](https://github.com/walidboulanouar/freefall) (MIT), and speech runs on
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache 2.0).
