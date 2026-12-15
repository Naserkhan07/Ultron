import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useAui, useAuiState } from "@assistant-ui/react";
import { MicIcon, MicOffIcon, SquareIcon, XIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import type { Approval } from "../api";
import { SPOKEN } from "../messages";
import { microphoneProblem, openEars, type Ears } from "./ears";
import { createMouth, spoken } from "./mouth";
import { Orb } from "./orb";
import type { OrbState } from "./orb-states";

/** Saying just one of these stops Ultron, with no answer. */
const STOP = /^(ok(ay)?[ ,]+)?(ultron[ ,]+)?(stop|wait|hold on|enough|quiet|shut up|ruko|bas|chup)( it)?([ ,]+(ultron|please))?[ .!]*$/i;
/** What the recogniser tends to make of a cough or a click. */
const NOISE = /^(you|thank you|thanks|bye|uh|um|hm+)[ .!]*$/i;

const wordsOf = (text: string) => text.toLowerCase().match(/[\p{L}\p{N}']+/gu) ?? [];

/** Whether the microphone most likely heard Ultron's own voice. */
function isEcho(heard: string, said: string) {
  const reply = new Set(wordsOf(said).map((w) => w.slice(0, 4)));
  const words = wordsOf(heard);
  return words.length > 0 && words.filter((w) => reply.has(w.slice(0, 4))).length / words.length >= 0.5;
}

/** Where the sentences that are finished end, or -1. */
function ready(text: string) {
  const fence = text.split("```").length % 2 === 0 ? text.lastIndexOf("```") : text.length;
  const ends = [...text.slice(0, fence).matchAll(/[.!?…।:](?=\s)|\n/g)];
  const last = ends[ends.length - 1];
  return last ? last.index + last[0].length : -1;
}

type Turn = { started: boolean; spoken: number; finished: boolean };

/**
 * Hands-free talking: Ultron listens, answers aloud and listens again. It uses
 * the chat that is open, so everything said is kept there too.
 */
export function VoicePage({
  approvals,
  answerApproval,
  onClose,
}: {
  approvals: Approval[];
  answerApproval: (id: string, approved: boolean) => Promise<void>;
  onClose: () => void;
}) {
  const aui = useAui();
  const messages = useAuiState((s) => s.thread.messages);
  const isRunning = useAuiState((s) => s.thread.isRunning);

  const [microphone, setMicrophone] = useState<"off" | "opening" | "on">("off");
  const [live, setLive] = useState("");
  const [speaking, setSpeaking] = useState(false);
  const [silences, setSilences] = useState(0);
  const [turn, setTurn] = useState<Turn>();
  const [queued, setQueued] = useState<string>();
  const [problem, setProblem] = useState<string>();
  const [beat, setBeat] = useState<"wake" | "success" | "error">();

  const ears = useRef<Ears | undefined>(undefined);
  const said = useRef({ text: "", until: 0 });
  const asked = useRef(new Set<string>());

  const mouth = useMemo(
    () =>
      createMouth((on) => {
        setSpeaking(on);
        if (on) return;
        said.current.until = Date.now() + 1500;
        setSilences((n) => n + 1);
      }),
    [],
  );
  const say = useCallback(
    (text: string) => {
      said.current.text += ` ${spoken(text)}`;
      mouth.say(text);
    },
    [mouth],
  );

  const flash = useCallback((kind: "wake" | "success" | "error", ms: number) => {
    setBeat(kind);
    setTimeout(() => setBeat((b) => (b === kind ? undefined : b)), ms);
  }, []);

  const interrupt = () => {
    mouth.stop();
    setSpeaking(false);
    said.current.until = Date.now() + 1500;
    setTurn(undefined);
    if (isRunning) aui.thread.cancelRun();
  };

  // What was heard is judged by what Ultron is doing at that moment.
  const hear = (text: string, finished: boolean) => {
    if (!text) return setLive("");
    const talking = mouth.busy;
    if ((talking || Date.now() < said.current.until) && isEcho(text, said.current.text)) return setLive("");
    if (STOP.test(text)) {
      if (talking || turn) interrupt();
      return setLive("");
    }
    // While Ultron works in silence only "stop" counts, so noise in the room
    // cannot break off a task.
    if (turn && !talking) return;
    if (talking && wordsOf(text).length >= 2) interrupt();
    else if (talking) return;
    if (!finished) return setLive(text);
    setLive("");
    if (NOISE.test(text)) return;
    setProblem(undefined);
    setQueued((old) => (old ? `${old} ${text}` : text));
  };
  const hearNow = useRef(hear);
  hearNow.current = hear;

  const listen = useCallback(async () => {
    setProblem(undefined);
    setMicrophone("opening");
    try {
      ears.current = await openEars({
        pauseMs: 1100,
        onLive: (text) => hearNow.current(text, false),
        onSentence: (text) => hearNow.current(text, true),
        onError: (error) => setProblem(`That could not be understood: ${error.message}`),
        onTaken: () => setMicrophone("off"),
      });
      setMicrophone("on");
      flash("wake", 700);
    } catch (error) {
      setProblem(microphoneProblem(error));
      setMicrophone("off");
      flash("error", 2600);
    }
  }, [flash]);

  const deafen = useCallback(() => {
    ears.current?.close();
    ears.current = undefined;
    setMicrophone("off");
    setLive("");
  }, []);

  // Opening this page is asking to talk, so it listens at once.
  useEffect(() => {
    let left = false;
    void listen().then(() => left && deafen());
    return () => {
      left = true;
      deafen();
      mouth.stop();
    };
  }, [listen, deafen, mouth]);

  // Send what was said, once an answer that was broken off has really ended.
  useEffect(() => {
    if (!queued || isRunning) return;
    setQueued(undefined);
    said.current = { text: "", until: 0 };
    setTurn({ started: false, spoken: 0, finished: false });
    aui.thread.append({ role: "user", content: [{ type: "text", text: SPOKEN + queued }] });
  }, [queued, isRunning, aui]);

  // Until the new answer begins, the messages are still those of the last one.
  const asking = messages.findLastIndex((m) => m.role === "user");
  const answers = turn && (turn.started || isRunning) ? messages.slice(asking + 1) : [];
  const answer = answers.flatMap((m) => m.content.flatMap((p) => (p.type === "text" ? [p.text] : []))).join("\n");
  const status = answers[answers.length - 1]?.status;
  const failure = status?.type === "incomplete" && status.reason === "error" ? String(status.error) : undefined;

  // Speak each sentence as soon as it is complete.
  useEffect(() => {
    if (!turn || turn.finished) return;
    const started = turn.started || isRunning;
    const finished = started && !isRunning;
    const rest = answer.slice(turn.spoken);
    const end = finished ? rest.length : ready(rest);
    if (end > 0) say(rest.slice(0, end));
    if (finished && failure) {
      setProblem(failure);
      flash("error", 2600);
      say("Sorry, the model did not answer. You can choose another one.");
    }
    if (end > 0 || started !== turn.started || finished)
      setTurn({ ...turn, started, finished, spoken: turn.spoken + Math.max(0, end) });
  }, [turn, isRunning, answer, failure, say, flash]);

  // The turn is over when the answer is complete and spoken.
  useEffect(() => {
    if (!turn?.finished || speaking || mouth.busy) return;
    setTurn(undefined);
    if (!failure) flash("success", 1800);
  }, [turn, speaking, silences, mouth, failure, flash]);

  // Nothing began: the agent is probably not running.
  useEffect(() => {
    if (!turn || turn.started) return;
    const timer = setTimeout(() => {
      setTurn(undefined);
      setProblem("Ultron did not answer. Is the agent running?");
      flash("error", 2600);
    }, 15_000);
    return () => clearTimeout(timer);
  }, [turn, flash]);

  useEffect(() => {
    for (const a of approvals) {
      if (asked.current.has(a.request_id)) continue;
      asked.current.add(a.request_id);
      say("I need your permission for this. Please look at the screen.");
    }
  }, [approvals, say]);

  const press = () => {
    if (turn || speaking) interrupt();
    else if (microphone === "on") deafen();
    else if (microphone === "off") void listen();
  };
  const pressNow = useRef(press);
  pressNow.current = press;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || (e.target as HTMLElement).closest?.("input, textarea, [role=menu], [role=dialog]")) return;
      if (e.key === "Escape") onClose();
      else if (e.code === "Space" && !(e.target as HTMLElement).closest?.("button:not([data-orb]), a")) {
        e.preventDefault();
        if (!e.repeat) pressNow.current();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const tool = answers[answers.length - 1]?.content.findLast((p) => p.type === "tool-call" && p.result === undefined);
  const toolName = isRunning && tool?.type === "tool-call" ? tool.toolName.replaceAll("_", " ") : undefined;
  const waiting = approvals.length > 0;
  const busy = Boolean(turn) || Boolean(queued);

  const state: OrbState =
    beat === "error" || beat === "wake"
      ? beat
      : speaking
        ? "speak"
        : busy
          ? toolName
            ? "tool"
            : "normal"
          : (beat ?? (microphone === "on" ? "listen" : "idle"));
  const label = waiting
    ? "Waiting for your permission"
    : speaking
      ? "Speaking"
      : busy
        ? toolName
          ? `Using ${toolName}`
          : "Thinking"
        : microphone === "on"
          ? "Listening"
          : microphone === "opening"
            ? "Opening the microphone…"
            : "Microphone is off";

  // The last thing said by you and by Ultron.
  const question = messages.findLast((m) => m.role === "user");
  const questionText = question?.content.map((p) => (p.type === "text" ? p.text : "")).join("");
  const reply = messages[messages.length - 1];
  const replyText =
    reply?.role === "assistant" ? spoken(reply.content.map((p) => (p.type === "text" ? p.text : "")).join("\n")) : "";

  return (
    // Always dark: the orb is made of light.
    <section
      aria-label="Voice Mode"
      className="dark text-foreground relative flex h-full flex-col items-center overflow-hidden bg-[radial-gradient(circle_at_50%_40%,#1d0d0d,#0c0b0b_55%,#080808)]"
    >
      <Button variant="ghost" size="icon" onClick={onClose} aria-label="Close Voice Mode" title="Close (Esc)" className="absolute top-3 right-3 z-10">
        <XIcon />
      </Button>

      <div className="flex min-h-0 flex-1 flex-col items-center justify-center">
        <button
          type="button"
          data-orb
          onClick={press}
          aria-label={busy || speaking ? "Stop Ultron" : microphone === "on" ? "Turn the microphone off" : "Turn the microphone on"}
          className="animate-in fade-in zoom-in-90 cursor-pointer rounded-full duration-500 outline-none focus-visible:ring-1 focus-visible:ring-white/20"
        >
          <Orb state={state} className="w-[min(34rem,56vh,80vw)]" />
        </button>
        <p role="status" className="text-muted-foreground -mt-6 text-[13px] tracking-wide">
          {label}
        </p>
      </div>

      <div className="flex min-h-36 w-full max-w-2xl flex-col items-center justify-start gap-2 px-6 text-center">
        {waiting ? (
          approvals.slice(0, 1).map((a) => (
            <div key={a.request_id} role="alert" className="border-foreground/15 bg-card w-full rounded-xl border p-4 text-left text-sm">
              <p className="font-medium">{a.tool_name.replaceAll("_", " ")}</p>
              <p className="text-muted-foreground mt-1">{a.findings_summary}</p>
              <pre className="mt-2 max-h-28 overflow-auto font-mono text-xs whitespace-pre-wrap">{a.exact_target}</pre>
              <div className="mt-3 flex gap-2">
                <Button size="sm" onClick={() => void answerApproval(a.request_id, true)}>
                  Allow
                </Button>
                <Button size="sm" variant="outline" onClick={() => void answerApproval(a.request_id, false)}>
                  Deny
                </Button>
              </div>
            </div>
          ))
        ) : live || queued ? (
          <p className="text-xl leading-relaxed text-balance">{queued ? `${queued} ${live}` : live}</p>
        ) : (
          <>
            {busy || speaking ? <p className="text-muted-foreground line-clamp-2 text-sm">{questionText}</p> : null}
            {busy || speaking || replyText ? (
              <p aria-live="polite" className="line-clamp-4 text-lg leading-relaxed text-balance">
                {busy || speaking ? (turn ? spoken(answer) : replyText) : replyText}
              </p>
            ) : (
              <p className="text-muted-foreground text-sm">
                Just start talking. Say “stop” or talk over Ultron to interrupt. Space turns the microphone on and off.
              </p>
            )}
          </>
        )}
        {problem ? <p role="alert" className="text-destructive line-clamp-3 text-sm">{problem}</p> : null}
      </div>

      <div className="pt-3 pb-8">
        <Button
          variant={microphone === "on" && !busy && !speaking ? "default" : "outline"}
          size="icon"
          onClick={press}
          aria-label={busy || speaking ? "Stop Ultron" : microphone === "on" ? "Microphone off" : "Microphone on"}
          className="size-12 rounded-full"
        >
          {busy || speaking ? <SquareIcon className="fill-current" /> : microphone === "off" ? <MicOffIcon /> : <MicIcon />}
        </Button>
      </div>
    </section>
  );
}
