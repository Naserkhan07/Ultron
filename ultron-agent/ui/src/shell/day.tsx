import { AlarmClockIcon, BellIcon, NewspaperIcon, PlayIcon, TimerIcon, Trash2Icon } from "lucide-react";
import { useAui } from "@assistant-ui/react";
import { useCallback, useEffect, useState, type FormEvent, type ReactNode } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { api } from "../api";

type Reminder = { id: string; kind: string; text: string; when: string; repeats: boolean };
type Routine = { name: string; steps: string[]; learned: boolean };
type Task = { name: string; steps: string[] };
type Day = { reminders: Reminder[]; routines: Routine[]; tasks?: Task[]; watching: boolean; learned: boolean; city: string | null };

const ICONS: Record<string, typeof BellIcon> = { alarm: AlarmClockIcon, timer: TimerIcon, briefing: NewspaperIcon };

function Section({ title, about, children }: { title: string; about: string; children: ReactNode }) {
  return (
    <section>
      <h2 className="text-sm font-medium">{title}</h2>
      <p className="text-muted-foreground mt-0.5 text-xs leading-relaxed">{about}</p>
      <div className="mt-3">{children}</div>
    </section>
  );
}

const rowClass = "border-foreground/10 flex items-start gap-3 border-t py-2.5 text-sm first:border-t-0";
const iconButton = "text-muted-foreground hover:text-foreground rounded-control grid size-7 shrink-0 place-items-center transition-colors";

/** Reminders, routines and what else Ultron does by itself. */
export function DayPage() {
  const aui = useAui();
  const [day, setDay] = useState<Day>();
  const [reminder, setReminder] = useState("");
  const [city, setCity] = useState("");
  const [name, setName] = useState("");
  const [steps, setSteps] = useState("");
  const [learnedName, setLearnedName] = useState("");
  const [busy, setBusy] = useState(false);
  const load = useCallback(() => void api<Day>("/day").then(setDay, () => {}), []);
  useEffect(() => {
    load();
    const timer = setInterval(load, 5000);
    return () => clearInterval(timer);
  }, [load]);

  const change = async (work: () => Promise<unknown>, after?: () => void) => {
    setBusy(true);
    try {
      await work();
      after?.();
      load();
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };
  const say = (text: string, after?: () => void) =>
    change(async () => toast.success((await api<{ said: string }>("/day/say", "POST", { text })).said), after);
  const onSubmit = (work: () => void) => (event: FormEvent) => {
    event.preventDefault();
    if (!busy) work();
  };

  if (!day) return null;
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto flex max-w-2xl flex-col gap-10 px-6 py-8">
        <Section title="Reminders and alarms" about="Say or write it as you would to a person. Ultron speaks it aloud when it is time, if it is running.">
          <form className="flex gap-2" onSubmit={onSubmit(() => reminder.trim() && void say(reminder, () => setReminder("")))}>
            <Input value={reminder} onChange={(e) => setReminder(e.target.value)} placeholder="Remind me at 5 to call Rahul" aria-label="New reminder" />
            <Button type="submit" disabled={busy || !reminder.trim()}>
              Add
            </Button>
          </form>
          <ul className="mt-2">
            {day.reminders.map((r) => {
              const Icon = ICONS[r.kind] ?? BellIcon;
              return (
                <li key={r.id} className={rowClass}>
                  <Icon className="text-muted-foreground mt-0.5 size-4 shrink-0" />
                  <span className="min-w-0 flex-1">
                    {r.text}
                    <span className="text-muted-foreground block text-xs">
                      {r.when}
                      {r.repeats ? ", repeats" : ""}
                    </span>
                  </span>
                  <button type="button" className={iconButton} disabled={busy} aria-label={`Delete ${r.text}`} onClick={() => void change(() => api(`/day/reminders/${r.id}`, "DELETE"))}>
                    <Trash2Icon className="size-3.5" />
                  </button>
                </li>
              );
            })}
          </ul>
          {day.reminders.length ? null : <p className="text-muted-foreground mt-3 text-sm">Nothing is waiting.</p>}
        </Section>

        <Section title="Morning briefing" about="Weather, meetings and unread mail from Outlook if it is open, reminders and news, read aloud. Mail and meetings stay on this PC. Say “good morning” at any time.">
          <form className="flex gap-2" onSubmit={onSubmit(() => city.trim() && void say(`my city is ${city}`, () => setCity("")))}>
            <Input value={city} onChange={(e) => setCity(e.target.value)} placeholder={day.city ? `Weather for ${day.city}` : "Your city, for the weather"} aria-label="Your city" />
            <Button type="submit" variant="outline" disabled={busy || !city.trim()}>
              Save
            </Button>
          </form>
          {day.reminders.some((r) => r.kind === "briefing") ? null : (
            <Button className="mt-2" variant="outline" size="sm" disabled={busy} onClick={() => void say("brief me every morning at 8")}>
              Every morning at 8
            </Button>
          )}
        </Section>

        <Section title="Routines" about="One phrase for several steps. Say the name, and Ultron does them all.">
          {day.watching || day.learned ? (
            <form
              className="border-foreground/15 mb-4 rounded-xl border p-3"
              onSubmit={onSubmit(() => learnedName.trim() && void say(`done, call it ${learnedName}`, () => setLearnedName("")))}
            >
              <p role="status" className="flex items-center gap-2 text-sm">
                {day.watching ? <span aria-hidden className="size-2 animate-pulse rounded-full bg-red-500" /> : null}
                {day.watching ? "Watching what you do. Passwords are never read." : "Learned. What is it called?"}
              </p>
              <div className="mt-2 flex gap-2">
                <Input value={learnedName} onChange={(e) => setLearnedName(e.target.value)} placeholder="Name of the routine" aria-label="Name of what was learned" />
                <Button type="submit" disabled={busy || !learnedName.trim()}>
                  Done
                </Button>
                <Button type="button" variant="outline" disabled={busy} onClick={() => void say("never mind")}>
                  Discard
                </Button>
              </div>
            </form>
          ) : (
            <Button variant="outline" size="sm" disabled={busy} className="mb-4" onClick={() => void say("watch me")}>
              Watch me and learn
            </Button>
          )}
          <ul>
            {day.routines.map((r) => (
              <li key={r.name} className={rowClass}>
                <span className="min-w-0 flex-1">
                  “{r.name}”
                  <ol className="text-muted-foreground mt-1 list-decimal pl-4 text-xs leading-relaxed break-words">
                    {r.steps.map((s, i) => (
                      <li key={i}>{s}</li>
                    ))}
                  </ol>
                </span>
                <button type="button" className={iconButton} aria-label={`Run ${r.name}`} onClick={() => aui.thread.append({ role: "user", content: [{ type: "text", text: r.name }] })}>
                  <PlayIcon className="size-3.5" />
                </button>
                <button type="button" className={iconButton} disabled={busy} aria-label={`Delete ${r.name}`} onClick={() => void change(() => api(`/day/routines/${encodeURIComponent(r.name)}`, "DELETE"))}>
                  <Trash2Icon className="size-3.5" />
                </button>
              </li>
            ))}
          </ul>
          <form
            className="mt-3 flex flex-col gap-2"
            onSubmit={onSubmit(() => void change(() => api("/day/routines", "PUT", { name, steps }), () => (setName(""), setSteps(""))))}
          >
            <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="Phrase, such as: start work" aria-label="Phrase of the routine" />
            <Textarea value={steps} onChange={(e) => setSteps(e.target.value)} rows={3} placeholder={"One step per line:\nopen Teams\nopen Outlook"} aria-label="Steps, one per line" />
            <Button type="submit" className="self-start" disabled={busy || !name.trim() || !steps.trim()}>
              Save routine
            </Button>
          </form>
        </Section>

        <Section
          title="Learned tasks"
          about="When a task of several steps has worked, Ultron remembers the steps and repeats them next time without asking a model. If one stops working, it is worked out anew."
        >
          <ul>
            {day.tasks?.map((t) => (
              <li key={t.name} className={rowClass}>
                <details className="min-w-0 flex-1">
                  <summary className="cursor-pointer break-words">{t.name}</summary>
                  <ol className="text-muted-foreground mt-1 list-decimal pl-4 text-xs leading-relaxed break-words">
                    {t.steps.map((s, i) => (
                      <li key={i}>{s}</li>
                    ))}
                  </ol>
                </details>
                <button
                  type="button"
                  className={iconButton}
                  disabled={busy}
                  aria-label={`Forget ${t.name}`}
                  onClick={() => void change(() => api("/day/tasks/forget", "POST", { name: t.name }))}
                >
                  <Trash2Icon className="size-3.5" />
                </button>
              </li>
            ))}
          </ul>
          {day.tasks?.length ? null : <p className="text-muted-foreground text-sm">Nothing learned yet.</p>}
        </Section>
      </div>
    </div>
  );
}
