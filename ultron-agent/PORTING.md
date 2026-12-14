# Porting checklist

Source: `QwenPaw/src/qwenpaw`, 1,215 Python files, 424,078 lines.
`FILES.csv` lists every Python file and its status.
Rust so far is a few thousand lines. "Partial" means a small part of the
area's behaviour exists, not that its files have been translated.

## Phase 1: the agent's daily work

| Area | Python files | Lines | Status |
|---|---|---|---|
| `app` (server, API, chats) | 182 | 84,329 | partial: chat, history, approvals, scheduled tasks (no heartbeat or inbox) |
| `providers` | 81 | 22,465 | partial: settings page, discovery, streaming for OpenAI, Claude and Gemini APIs; DashScope, Responses and sign-in not started |
| `agents` (agent loop, tools, memory use, skills) | 240 | 95,212 | partial: loop, 12 tools, summarising, using skills |
| `runtime` | 38 | 12,293 | not started |
| `loop`, `tool_calls`, `hooks` | 44 | 5,853 | partial: stop and tool results |
| `memory`, `token_usage`, `agent_stats` | 12 | 2,695 | partial: notes and word search |
| `config`, `envs`, `utils`, `schemas` and top-level files | 57 | 15,546 | partial |

## Phase 2: safety and reliability

| Area | Python files | Lines | Status |
|---|---|---|---|
| `security`, `governance`, `sandbox` | 42 | 24,193 | partial: approval rules only, no sandbox |
| `checkpoints`, `backup` | 34 | 9,074 | not started |

## Phase 3: features

| Area | Python files | Lines | Status |
|---|---|---|---|
| `modes` | 36 | 7,756 | not started |
| `drivers` (MCP) | 26 | 6,046 | partial: stdio and streamable HTTP tools; SSE, sign-in and access rules not started |
| `browser` | 55 | 11,391 | not started |
| `plugins` | 142 | 60,429 | not started |
| `channel_protocol` | 26 | 7,858 | not started |
| `cli` | 59 | 21,222 | not started |
| `hub`, `market`, `pawapp` | 65 | 16,938 | not started |
| `portability`, `remote_access`, `tunnel`, `services` | 62 | 19,218 | not started |
| `tauri`, `observability`, `user_assets`, `_compat` | 14 | 1,560 | not started |

The `utils` row's total includes top-level files; `schemas` is among them.

## Outside QwenPaw's Python

| Part | Plan |
|---|---|
| FreeLLMAPI server (TypeScript, about 85,000 lines) | port after phase 1 |
| Web console (TypeScript) | keep: it runs in the browser, and rewriting it would not speed up the agent |
| Python plugins and skills you install | would need a Python process even after the port |

## Measured, 2026-12-12

Same machine, same instant fake model, median of 7 short replies.

| | Python | Rust |
|---|---|---|
| Ready after start | 12.4 s | 0.5 s |
| Memory | 326 MB | 24 MB |
| Full reply, excluding model time | 390 ms | 9 ms |

Python does far more on each reply than the Rust version does today, so the
reply gap will narrow as features are ported.
