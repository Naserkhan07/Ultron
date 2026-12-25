# Ultron roadmap: what each listed project adds

Ultron is one Rust app (`ultron-agent`). Ideas are re-built in Rust here; no
code is copied from other projects unless its licence allows it and it is
credited.

## Done

| Idea | From | In Ultron |
|---|---|---|
| Master orchestrator, 12 agents, goal → plan → execute → review → improve | the Ultron images | `src/agents.rs`: `consult_agent` (Architect, Builder, Researcher, Trader, Creator, Operator, Marketer, Sales, Memory, Critic, Evolver, Guardian) |
| Models working together on one task ("round tables") | KevRojo/Dulus | `round_table`: the active model plus up to two free models from other providers answer in parallel |
| Long-term memory, skills, scheduled tasks, approvals | QwenPaw, hermes-agent | already ported (`memory.rs`, `skills.rs`, `cron.rs`, `approvals.rs`) |
| Desktop control of native apps | agent-desktop, Windows-Use | `desktop.rs` drives `tools/agent-desktop.exe`; every action asks |
| Every configured model, free ones marked | OpenCode console, awesome-free-models | model picker with search, a Free tab and one tab per provider |
| Local speech in and out | WhisperLiveKit, Open Ultron | `speech.rs` (Moonshine + Supertonic through sherpa-onnx) |
| Approvals streamed to the UI | ag-ui | approval cards in the console |
| Seeing the screen | OmniParser (idea) | Only screenshots: `src/finder.rs` reads text and icons with their places on this PC, `src/eyes.rs` has a local vision model (Ollama) name icons in the background. The accessibility tree is used only to find the canvas of a drawing app and to notice what the user clicks when teaching a routine |
| Browser control | | Works in the user's own browser, seen in screenshots like every app. There is no separate browser. Password and card fields are refused |
| Choosing tools | | `src/toolbox.rs`: every tool can be switched off in the composer |
| Interface | assistant-ui/assistant-ui (MIT) | `ui/`: assistant-ui's own components, built with Vite into `console/` |
| Windows control at the window, pixel and key level | Jeomon/Windows-Use (MIT) | `src/winctl.rs`, the `windows` tool: list/focus/minimize/maximize/restore/move/resize/close windows; click, double/right/middle click, move, drag, scroll; type text; press shortcuts; new/next/previous/close virtual desktop; wait; screen size. Everything but wait and screen size asks |
| Memory recalled before every turn, with citations | tinyhumansai/openhuman | `memory::recall` adds matching notes (file:line) to each turn |

## Windows-Use, item by item

| Windows-Use | Ultron |
|---|---|
| click, type, scroll, move/drag, shortcut | `windows` tool (pixels, keys) and `desktop` tool (named buttons through UI Automation) |
| app_tool: launch, switch, resize | `desktop launch`, `windows focus/move_resize/minimize/maximize` |
| shell_tool | `execute_shell_command` (PowerShell) |
| scrape_tool (browser accessibility tree) | `desktop snapshot` on the browser window, or `web_fetch` |
| desktop_tool: virtual desktops | `windows new/next/previous/close_desktop`; renaming a desktop has no public Windows API, so it is left out |
| wait_tool, done | `windows wait`; the agent loop ends turns itself |
| file, memory tools | file tools, `remember`, `memory_search` |
| multi_select, multi_edit | repeated `desktop` calls (ctrl+click via `windows`) |
| STT/TTS | local speech (`speech.rs`) |

## OpenHuman (GPL-3.0): what Ultron has and lacks

OpenHuman's code is GPL-3.0, so copying it would put Ultron under the GPL.
Its ideas are re-built here instead.

| OpenHuman | Ultron |
|---|---|
| Agent loop, tools, MCP, skills, cron, approvals | yes |
| Local models and many providers, model choice | yes |
| Memory recalled every turn with citations | yes (word match; no embeddings yet) |
| Browser and desktop control | yes, both from screenshots read on this PC |
| Voice: dictation, spoken replies | yes: dictation, read-aloud and an interruptible Voice Mode |
| Search engines, Deep Research | one search service; more engines not yet |
| Token compression for large tool output (RLM) | large output is cut, not compressed or searchable yet |
| Tool search over many tools (Jev) | not needed yet (about 20 tools) |
| Image and video generation | not yet |
| 119 OAuth apps, 14 messaging channels (Telegram, email ...) | not yet |
| Durable workflow graphs | scheduled tasks only |
| Sandboxed execution, Privacy Mode | approvals only; no sandbox or local-only switch yet |
| Per-call cost and token usage, run journals | not yet |

## Next, in order

2. **Push-to-talk and wake word** (openless, Open Ultron): a global hotkey in the launcher, recording with `cpal`, transcribed by the local speech model.
4. **Agent trail** (agenttrail): a page listing each run's plan, tool calls and file edits from the saved chats.
5. **Self-improvement loop** (google-research/harness2): the Evolver's suggestions saved as versioned skill and prompt changes the user accepts.
6. **Uptime checks** (uptime-kuma): a scheduled-task template that checks sites and reports.
7. **Job search and leads** (JobCraft, ai-job-scraper, google-maps-scraper, customer-finder skill): skills that search public listings and draft, never send.
8. **Architecture diagrams** (archify): a skill that writes a one-page HTML diagram of a folder.
9. **Video clips and explainers** (neonclipping, motion-educator, roblox-story-lite): skills that call ffmpeg; needs ffmpeg installed.
10. **Faster local models** (openvino): an OpenVINO-backed local provider for Intel CPUs/NPUs.

## Not inside Ultron

These are separate products, better installed on their own than rebuilt in Ultron:
Kiri (Docker Desktop replacement), Muelle (taskbar dock), YouPI-PG (payment
gateway), emuly (Android emulator in Codespaces), TRELLIS-Studio (3D),
opengame (game studio), rea (reverse engineering), rust-anything (a Rust
rewrite checker, useful for porting the rest of QwenPaw), ascii-magic-art.

The Trader agent researches and paper-tests only. It never places trades or
moves money; that stays the user's own action.
