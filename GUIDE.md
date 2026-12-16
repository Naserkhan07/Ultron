# Ultron user guide

- [Talk to Ultron](#talk-to-ultron)
- [Chat](#chat)
- [Things to try](#things-to-try)
- [Models and limits](#models-and-limits)
- [Better speech recognition](#better-speech-recognition)
- [When something goes wrong](#when-something-goes-wrong)

## Talk to Ultron

![Ultron speaking an answer in Voice Mode](assets/readme/voice-mode.png)

Open **Voice Mode** from the sidebar or with `Alt+Shift+V`, and just talk.

| To | Do this |
|---|---|
| Ask | Speak. Ultron answers after about two seconds of quiet, and waits longer if you stop in the middle of a sentence. |
| Send at once | Press `Enter`. |
| Add something | Keep talking. If Ultron has only just started thinking, it joins both parts into one question. |
| Interrupt | Say "stop", talk over it, or press `Space`. |
| Turn the microphone on or off | Press `Space` or click the orb. |
| Leave | Press `Esc`. |

To dictate into the message box instead, click the **microphone** there. `Enter` sends, and `Esc`
stops while keeping the text.

![Dictation: the orb glows while words appear in the message box](assets/readme/dictation.png)

Turn the microphone off when you talk to someone else. In Voice Mode, what Ultron hears is sent to
your model when you pause.

## Chat

- **`/table`, `/cite`, `/simple`** at the start of a message ask for a table, for sources, or for
  plain words.
- **Quote:** select text in an answer and click **Quote** to ask about that part.
- **Edit or redo:** use the pencil on your message, or the circular arrow under an answer.
- **Read aloud:** use the speaker under an answer.
- **Tools:** the **All tools** button switches each tool on or off.

| Shortcut | Does |
|---|---|
| `Alt+Shift+O` | New chat |
| `Alt+↑` / `Alt+↓` | Previous or next chat |
| `Alt+Shift+R` | Rename |
| `Alt+Shift+P` | Pin or unpin |
| `Alt+Shift+X` | Archive or restore |
| `Alt+Shift+H` | Show or hide the sidebar |
| `Alt+Shift+V` | Voice Mode |
| `Alt+Shift+C` | Go to the message box |

## Things to try

These run at once, without a model:

- "Open Teams", "open my Gmail", "open the Downloads folder", "chrome kholo"
- "Search YouTube for lo-fi music", "google train timings to Chennai"
- "Close Calculator", "maximize Chrome", "show the desktop"
- "Scroll down", "next tab", "volume up", "pause the music"

These are worked out step by step:

- "Use Calculator to work out 48 times 17."
- "Open Settings and tell me which edition of Windows I have."
- "Go to Wikipedia, search for Alan Turing, and tell me when he was born."
- "Find every PDF in my Documents folder."
- "Remember that I like short answers."
- "Plan a small project to learn Rust, and ask the critic to review the plan."
- "Ask three models which laptop is better for programming, and combine the answers."

## Models and limits

Click the model name to search all models or open the **Free** tab.

**Smart thinking** lets the model think first only for questions that need it, such as sums, code
or plans. Click it to switch thinking off completely. Some models are marked **Always thinks**:
they use more of your provider's limit even for "hi".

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

## Better speech recognition

Ultron comes with a small recogniser. In our tests with computer voices, a bigger one made about
half as many mistakes with Indian English in a noisy room. Both run on your PC.

1. Download
   [moonshine-base-en-quantized](https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-moonshine-base-en-quantized-2026-02-27.tar.bz2)
   (106 MB).
2. Unpack it into `ultron-agent\models\stt-base`, so that
   `ultron-agent\models\stt-base\encoder_model.ort` exists.
3. Restart Ultron.

## When something goes wrong

| Problem | Try |
|---|---|
| "Model is unavailable" or no answer | Choose another model. **Kilo Auto (Free Router)** is a good one to test with. |
| "Too many requests" | You have used up that provider's free limit. Wait for it to reset, or use another provider. |
| Wrong words | Speak closer to the microphone, use a headset, and install the bigger recogniser above. |
| Words you did not say | Something else was heard. Turn the microphone off between questions. |
| Ultron hears itself | Use headphones or turn the speakers down. |
| The microphone does not open | Allow it in Windows Settings > Privacy & security > Microphone. |
| "Not running" in the sidebar | Close the window and open `Start Ultron.cmd` again. The log is in `%USERPROFILE%\.ultron\ultron.log`. |
| It stopped halfway | You turned to another window, or said no to a step. Ask it to go on. |
| A website wants a sign-in | Ultron works on websites in its own browser window. Sign in there yourself once. |
| It does the wrong thing | Small free models make mistakes. Try a larger model for longer tasks. |
