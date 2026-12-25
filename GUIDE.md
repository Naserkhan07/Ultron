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
| Ask | Speak. Ultron answers after about a second of quiet, and waits longer if you stop in the middle of a sentence. |
| Send at once | Press `Enter`. |
| Add something | Keep talking. If Ultron has only just started thinking, it joins both parts into one question. |
| Interrupt | Say "stop", talk over it, or press `Space`. |
| Turn the microphone on or off | Press `Space` or click the face. |
| Leave | Press `Esc`. |


Ultron is another character every 5 seconds, and there are 138 of them: animals such as a fox, a dragon and an owl, a galaxy and a volcano,
robots and an astronaut, a wizard and a knight, food such as a burger and bubble tea, and more. It holds a hand to its ear while it listens.

It has 160 animations. With nothing to do it plays the guitar, juggles, goes fishing, pulls a rabbit out of a hat, turns a somersault,
waters a plant or raises its hat, and at least 60 others come before one is back. While it thinks a light bulb goes on, while it works it
hammers, types on a laptop or turns gears, and when a task is done it lifts a trophy. Speak, and it stops at once and listens.

### The floating face

Press `Ctrl+Shift+Space` in any app, or click the sound wave button at the top right of the Ultron window. The big window goes
away and a small face stays on top of your other apps, with a line that says what Ultron is doing.

- Talk as in Voice Mode. Click the face to stop Ultron or to turn the microphone on and off.
- Only its body and its words take up room: you can see and click your app right beside it. Drag the face to move it. **Allow** and **Deny** appear under it when Ultron needs a yes.
- Click the pencil beside the status to type a task instead of saying it. `Enter` sends, `Esc` closes the box. The microphone
  rests while the box is open.
- Press `Ctrl+Shift+Space` again, or the arrows beside the status, to go back with the same chat.
- The pointer moves to what Ultron is about to press. Move the mouse and it lets go.

The first time, open Voice Mode in the big window once and allow the microphone there.

To dictate into the message box instead, click the **microphone** there. `Enter` sends, and `Esc`
stops while keeping the text.

![Dictation: Ultron listens while words appear in the message box](assets/readme/dictation.png)

Turn the microphone off when you talk to someone else. In Voice Mode, what Ultron hears is sent to
your model when you pause.

## Chat

- **`/table`, `/cite`, `/simple`** at the start of a message ask for a table, for sources, or for
  plain words.
- **Quote:** select text in an answer and click **Quote** to ask about that part.
- **Edit or redo:** use the pencil on your message, or the circular arrow under an answer.
- **Read aloud:** use the speaker under an answer.
- **Any app:** say what to press in any open app, also a game or a player. Ultron finds the text and the icons in its window with their exact
  place, on your PC. An icon it does not know it points at first and reads its tip. If there is no tip, it does not press blindly.
- **Mouse by voice, at once:** say what is written on it: "click Save", "double click Recycle Bin", "right click Desktop", "Save pe click karo".
  If several have the same name, say which: "click the second Play", "click the top right Close". Also: "move the mouse to Settings",
  "move the mouse left", "click here", "close the tab", "close this window". These use no AI model, so they are fast. Descriptions
  such as "click the blue one" still need a model and take longer.
- **Also at once:** "maximize it", "close it", "click the Windows button", "what's the time", and with Calculator in front
  "55 plus 23". Several steps in one sentence work too: "open calculator, maximize it and add 20 and 30". If an app's name is
  misheard, Ultron takes the installed app that sounds like it.
- Moving the mouse, clicking, dragging, scrolling, and opening or closing apps, tabs and windows never ask, whatever the button says.
  Ultron still asks before other commands, before pressing Enter where that sends something, and before deleting files with the keyboard.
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
| `Ctrl+Shift+Space` | Floating face, from any app |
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
- "When I say good night, answer sleep well." Ultron keeps this at once and always answers so.
- "Plan a small project to learn Rust, and ask the critic to review the plan."
- "Ask three models which laptop is better for programming, and combine the answers."

## Websites

Ultron works only in your own browser (Brave, Chrome, Edge and others), where you are signed in; it has none of its own.

It sees the page, and every other app, in a screenshot. The text, the icons and their exact place are read on your PC;
for a bigger task an AI looks at the picture too (see below). Just before a click it checks that the right thing is still there. If something is not in view on a page, it
scrolls to look for it.

The screenshot is the whole screen: the app in front from edge to edge with its open menus, and the Windows taskbar below
it. One pixel in it is one pixel on your screen, at any display scaling, so a place found in it is the place that gets
clicked. If the app and the taskbar have a button of the same name, such as "Search", the app's is meant. Other apps that
stand beside the one in front are not read, and what a small window on top hides is left out. If other windows cover the
app, its window is pictured on its own.

After every click it waits for the answer, takes a new screenshot and only then makes the next click. If nothing at all
happened, it tries once more; what saves, sends or deletes is never clicked twice. If still nothing happens, it stops and says so.

For a bigger task Ultron also looks up how it is done. The web is searched while it already works, so nobody waits for it. Only
the kind of task and the name of the app or website are searched for ("how to create a work item in polarion"). Names and
texts to be written are left out as far as Ultron can tell them apart. What the screen shows always counts more than what the web says.

A bigger task, such as "create a work item named door sensor", is done by an AI that sees pictures:

1. First it makes sure what you want. A quick AI judges your words alone, without the screen: is this something to do on the
   screen, something to remember, or just talk? Text that stands on the screen, such as an old chat, is never taken for your request.
2. Another AI gets the real screenshot and your words, and writes down the whole task click by click.
3. It gives the exact place of the first click. If the text read there is another one, nothing is clicked and it looks again.
4. What it can see already, such as the next boxes of a form, it gives in the same answer. Ultron still takes a screenshot after
   every single step, and goes on only if the page is as expected. Otherwise, and before anything is saved or sent in a
   form with several boxes, the AI looks at a new screenshot first.
5. This goes on until every part is done. At the end it must name the step that did each part of your sentence; if one is
   missing it goes on, or tells you what is not done. Something new has to be seen with its name before it counts as saved, and it is
   never made a second time on a guess.

It understands a word that was misheard ("creative work item"), uses the help a page shows ("Click New to create a
Document"), and chooses the type itself if you leave it open. One look takes about 4 to 6 seconds, most of it the
free AI's answer; a new work item takes about half a minute, a new document with text about a minute. If no AI that sees answers,
Ultron says so and goes on with the text it can read.

**These screenshots go to a free AI provider, mostly Google, which may keep them.** They show the app in front and the
taskbar, not your other windows. Do not give Ultron tasks on confidential pages, such as those of a customer. Models that
point most exactly are asked first: Gemini Flash-Lite. For that, add a free Google key in Settings.

What it types has to show up in the box, or it tries another way. A box of one line is filled anew; in a document or a large
box your text stays and the new one gets its own line. If it lands in a wrong line, Ultron takes it back and aims again. For the end of a long document it goes there first.
It types into a chat with other people only if you asked for that. When a dialog is open, it looks
only at the dialog, and a click that did nothing is not repeated. This is slower than many clicks at once, but it clicks the right thing.

- "Click on Work Items", "click the second Edit", "write door sensor in Title"
- Shorter works too: "edit", "requirement", "select test run", "open reports", "click A, B and then C", "Edit pe click karo".
  A bare "send", "save" or "delete" never clicks something by its name; say "click on Delete" for that.
- Passwords, codes and card numbers you always fill in yourself.
- Buttons that are only an icon get their name from a vision model on your PC, if you have
  [Ollama](https://ollama.com) with a model that can see pictures, such as `qwen3.5:2b`. It learns a few icons after each
  look, so a new app is known better the second time. Until then, Ultron rests the mouse on an icon to read its tip.
- Small print can be misread. A wrong letter is forgiven, a wrong number never: NAD-500 is not NAD-540.

## It learns from its own work

When a task of several steps has worked, Ultron remembers the steps. Ask for it again and it repeats them
without asking a model. The words you gave it may change: after "make a system requirement named brakes" it also
knows "make a system requirement named door sensor".

- "What have you learned?" lists the tasks. They are also under **Reminders & routines**.
- "That was wrong" makes it forget the way it just did something. "Forget everything you learned" clears all.
- If a remembered way stops working, Ultron forgets it and works the task out anew.

It only remembers tasks that went through cleanly, never ones about "the latest mail" or "today", which
are different each time. What it learned stays on your PC.

## Put the whole team on a goal

Type `/team` and what you want, for example `/team Find the three best free video editors and make
a comparison in Word`. Then:

1. The **architect** splits the goal into at most six steps.
2. A specialist does each step with its own tools. You see each one in the chat; click it to see
   what it really did.
3. The **critic** opens the result and checks it. If something is missing it is repaired and
   checked once more.
4. The **evolver** may suggest one lesson for next time. It is saved only if you say yes.

| Who | What they can use |
|---|---|
| Researcher, trader, creator, marketer, sales | Web search, files, Word and PowerPoint |
| Builder | The same, and commands, to run and test code |
| Operator | Apps, websites, mouse and keyboard, files and commands |
| Critic, memory | Reading only |
| Architect, evolver, guardian | Advice only |

- **You are still asked** before anything risky, and saying no or pressing Escape twice stops the team.
- **The trader does not trade** and sales does not send messages: they have no tool for it. They
  write research and drafts for you.
- A team run takes minutes and 15 to 60 requests of your free limit, so use it for big jobs only.
- A scheduled task may start with `/team` too, to work on a goal every day. It saves no lessons.

## Drawing

Ask for a clock, a diagram, a logo or a simple scene. A board opens and you watch it being drawn.
Then ask for changes, such as "make the rim red", or save it there as a picture or SVG.

Ultron can also draw with the mouse in a paint app or drawing website that is open. This is
experimental: it uses one colour, and small letters may come out unclear. Move the mouse to stop it.

## Models and limits

You never choose a model. Ultron keeps the free models of several providers in a line and asks the
first one. If it is used up, no longer free, broken or silent for 12 seconds, the next one goes on from
the same point. Ultron reads what is free from the providers' own lists, and never uses a model that
costs money.

Models answer directly, without thinking first. To choose, open **Settings** (the gear at the top
right) and switch on **Thinking button**. A **Thinking off** button then appears in the message box;
click it to let the model think before it answers. While it is off, models
that cannot stop thinking are not used.

### Add more free models

Kilo Code and OpenCode work without an account. Every free account you add makes it less likely that
all models are used up. Open **Settings** (the gear at the top right), click **Add key**,
follow the link to get your free key, and paste it. Keys are stored encrypted on your PC.

![Settings: the free providers, each with a link to add a key](assets/readme/settings.png)

| Provider | What it asks for |
|---|---|
| Google Gemini, Groq, Cohere, Z.AI, OpenRouter | An account, no card |
| NVIDIA NIM | A free developer account |
| Cloudflare | An account, no card, and your account ID |
| Runcrate, Vaaya | A GitHub account at least 30 or 90 days old |
| ModelScope, Gonka Broker, AxForge | An identity check, a phone number, or a card that is not charged |

Free providers may keep or learn from what you send. Read their terms before you share anything private.

Once a day Ultron reads a public list of free offers. "Any new free models?" tells you what is new and what has
ended. New models at a provider you already use join the line by themselves, but only if that provider is known to need
no bank card.

### Use a server of your own

Any server that speaks the OpenAI format works. Save a file such as
`%USERPROFILE%\.ultron\providers\my-server.json`, without the key:

```json
{
  "id": "my-server",
  "name": "My server",
  "is_custom": true,
  "own_server": true,
  "base_url": "https://example.com/v1",
  "extra_models": [{ "id": "my-model", "name": "My model" }]
}
```

Then open **Settings**, click **Add key** next to it and paste the key. Ultron tries each model and
says what it can do. Those that can use tools are asked first, before the free models.

## Better speech recognition

Ultron comes with a small recogniser that knows only English. Two bigger ones make it much better.
All of them run on your PC, and your voice is not sent anywhere.

**Hindi and Hinglish (recommended).** Writes the words while you speak, in Latin letters as you
would type them: "kal subah nau baje yaad dilana". It needs about 1 GB of memory.

1. Download
   [nemotron-3.5-asr-streaming](https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11.tar.bz2)
   (475 MB).
2. Unpack it and put its files into `ultron-agent\models\stt-live`, so that
   `ultron-agent\models\stt-live\encoder.int8.onnx` exists.

**Better English.**

1. Download
   [moonshine-base-en-quantized](https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-moonshine-base-en-quantized-2026-02-27.tar.bz2)
   (106 MB).
2. Unpack it into `ultron-agent\models\stt-base`, so that
   `ultron-agent\models\stt-base\encoder_model.ort` exists.

Then restart Ultron. With both, it notices by itself which language you speak.

### Only your voice

Ultron can ignore other people and a TV. It needs two free files (about 100 MB), which run on your PC:

1. Download [VoxLock](https://github.com/k2-fsa/sherpa-onnx/releases/download/speech-enhancement-models/sherpa-onnx-voxlock-int8.tar.bz2)
   (72 MB), unpack it and put `enroll.onnx` and `chunk_int8.onnx` into `ultron-agent\models\voxlock`.
2. Download the [voice print model](https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/wespeaker_en_voxceleb_CAM++.onnx)
   (29 MB) and save it in the same folder as `print.onnx`.
3. Restart Ultron, open Voice Mode, click **Listen only to my voice** and read the text aloud in a quiet room.

If it ignores you too often ("Not your voice, ignored"), click **Learn again** and speak as you normally do.

## When something goes wrong

| Problem | Try |
|---|---|
| "All free models are busy or used up" | Wait as long as it says, or add another free account in **Settings**. |
| "Too many requests" | You have used up that provider's free limit. Wait for it to reset, or use another provider. |
| Wrong words | Speak closer to the microphone, use a headset, and install the bigger recogniser above. |
| Words you did not say | Something else was heard. Turn the microphone off between questions. |
| Ultron hears itself | Use headphones or turn the speakers down. |
| The microphone does not open | Allow it in Windows Settings > Privacy & security > Microphone. |
| "Not running" in the sidebar | Close the window and open `Start Ultron.cmd` again. The log is in `%USERPROFILE%\.ultron\ultron.log`. |
| It stopped halfway | You turned to another window, or said no to a step. Ask it to go on. |
| A website wants a sign-in | Sign in yourself in your browser, then ask again. |
| It does the wrong thing | Small free models make mistakes. Ask again in other words, or one step at a time. |
