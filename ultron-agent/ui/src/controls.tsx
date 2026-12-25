import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { BrainIcon, CheckIcon, SettingsIcon, WrenchIcon } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Switch } from "@/components/ui/switch";
import { cn } from "@/lib/utils";
import { api } from "./api";
import { setWakeWord, wakeWordOn } from "./voice/wake";

type Thinking = { feature: boolean; on: boolean };
const NO_THINKING: Thinking = { feature: false, on: false };

const ThinkingContext = createContext<{
  thinking: Thinking;
  change: (what: { feature?: boolean; on?: boolean }) => void;
}>({ thinking: NO_THINKING, change: () => {} });

export function ThinkingProvider({ children }: { children: ReactNode }) {
  const [thinking, setThinking] = useState(NO_THINKING);
  useEffect(() => void api<Thinking>("/thinking").then(setThinking, () => {}), []);
  const change = (what: { feature?: boolean; on?: boolean }) =>
    void api<Thinking>("/thinking", "PUT", what).then(setThinking, (e) => toast.error(String(e.message ?? e)));
  return <ThinkingContext.Provider value={{ thinking, change }}>{children}</ThinkingContext.Provider>;
}

/** In the message box, only if the feature is switched on in the settings. */
export function ThinkingToggle() {
  const { thinking, change } = useContext(ThinkingContext);
  if (!thinking.feature) return null;
  return (
    <Button
      variant="ghost"
      size="sm"
      aria-pressed={thinking.on}
      onClick={() => change({ on: !thinking.on })}
      title={
        thinking.on
          ? "The model thinks before it answers. Slower, and uses more of your limit."
          : "The model answers directly."
      }
      className={cn(
        "rounded-control h-7 gap-1.5 text-[13px] font-normal",
        thinking.on ? "text-foreground bg-foreground/[0.06]" : "text-muted-foreground hover:text-foreground",
      )}
    >
      <BrainIcon className="size-3.5" />
      {thinking.on ? "Thinking on" : "Thinking off"}
    </Button>
  );
}

type Account = { id: string; name: string; note: string; key_page: string; needs_account: boolean; added: boolean };

/** Free providers that want a key of your own. Keys are stored encrypted here. */
function FreeAccounts() {
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [editing, setEditing] = useState<string>();
  const [key, setKey] = useState("");
  const [account, setAccount] = useState("");
  const [saving, setSaving] = useState(false);
  const [offers, setOffers] = useState("");
  useEffect(() => void api<{ said: string }>("/free-offers").then((o) => setOffers(o.said), () => {}), []);
  useEffect(() => void api<Account[]>("/free-accounts").then(setAccounts, () => {}), []);

  const save = async (id: string, api_key: string) => {
    setSaving(true);
    try {
      setAccounts(await api<Account[]>(`/free-accounts/${id}`, "PUT", { api_key, account_id: account }));
      setEditing(undefined);
      setKey("");
      setAccount("");
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving(false);
    }
  };
  const link = "text-muted-foreground hover:text-foreground cursor-pointer text-xs underline underline-offset-2 transition-colors";

  return (
    <section className="border-t pt-3">
      <h3>More free models</h3>
      <p className="text-muted-foreground mt-0.5 text-xs leading-relaxed">
        Ultron switches between free models by itself. Every free account you add here makes it less likely to run out.
      </p>
      {offers ? <p className="text-muted-foreground mt-2 text-xs leading-relaxed">Checked every day: {offers}</p> : null}
      <ul className="mt-2">
        {accounts.map((a) => (
          <li key={a.id} className="border-foreground/10 border-t py-2 first:border-t-0">
            <div className="flex items-center justify-between gap-3">
              <span>{a.name}</span>
              {a.added ? (
                <span className="flex items-center gap-3">
                  <span className="flex items-center gap-1 text-xs">
                    <CheckIcon className="size-3" /> Added
                  </span>
                  <button type="button" className={link} onClick={() => void save(a.id, "")} aria-label={`Remove the ${a.name} key`}>
                    Remove
                  </button>
                </span>
              ) : (
                <button
                  type="button"
                  className={link}
                  aria-expanded={editing === a.id}
                  onClick={() => {
                    setKey("");
                    setEditing(editing === a.id ? undefined : a.id);
                  }}
                >
                  Add key
                </button>
              )}
            </div>
            <p className="text-muted-foreground text-xs">{a.note}</p>
            {editing === a.id ? (
              <form
                className="mt-2 flex flex-col gap-2"
                onSubmit={(event) => {
                  event.preventDefault();
                  if (key.trim() && !saving) void save(a.id, key);
                }}
              >
                {a.key_page ? (
                  <a href={a.key_page} target="_blank" rel="noreferrer" className={link}>
                    1. Get your free key from {a.name}
                  </a>
                ) : null}
                {a.needs_account ? (
                  <input
                    value={account}
                    onChange={(event) => setAccount(event.target.value)}
                    placeholder="Account ID"
                    aria-label={`${a.name} account ID`}
                    className="border-foreground/15 focus-visible:border-foreground/40 rounded-control h-8 border bg-transparent px-2 text-[13px] outline-none"
                  />
                ) : null}
                <div className="flex gap-2">
                  <input
                    type="password"
                    autoComplete="off"
                    autoFocus
                    value={key}
                    onChange={(event) => setKey(event.target.value)}
                    placeholder={a.key_page ? "2. Paste it here" : "Paste the key here"}
                    aria-label={`${a.name} key`}
                    className="border-foreground/15 focus-visible:border-foreground/40 rounded-control h-8 min-w-0 flex-1 border bg-transparent px-2 text-[13px] outline-none"
                  />
                  <Button type="submit" size="sm" disabled={saving || !key.trim()}>
                    {saving ? "Checking…" : "Save"}
                  </Button>
                </div>
              </form>
            ) : null}
          </li>
        ))}
      </ul>
    </section>
  );
}

/** Off until the user wants it: the microphone is open all the time then. */
function WakeWord() {
  const [on, setOn] = useState(wakeWordOn);
  return (
    <label className="flex cursor-pointer items-start justify-between gap-4 border-t pt-3">
      <span>
        “Hey Ultron”
        <span className="text-muted-foreground mt-0.5 block text-xs leading-relaxed">
          Say it from any app and Ultron comes, as long as it is running, also minimized. The microphone stays on for this; it is
          listened to on this PC only.
        </span>
      </span>
      <Switch
        checked={on}
        onCheckedChange={(next) => {
          setOn(next);
          setWakeWord(next);
        }}
        aria-label="Hey Ultron"
      />
    </label>
  );
}

type PhoneState = { ready: boolean; on: boolean; bot: string; paired: boolean; name: string; code: string | null; problem: string | null };

/** Ultron on the phone, through the user's own Telegram bot. */
function Phone() {
  const [phone, setPhone] = useState<PhoneState>();
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState(false);
  const load = useCallback(() => void api<PhoneState>("/phone").then(setPhone, () => {}), []);
  useEffect(load, [load]);
  // Until the code was sent from the phone.
  const pairing = phone?.on && !phone.paired;
  useEffect(() => {
    if (!pairing) return;
    const timer = setInterval(load, 2000);
    return () => clearInterval(timer);
  }, [pairing, load]);
  if (!phone) return null;

  const change = async (method: string, body?: unknown) => {
    setBusy(true);
    try {
      setPhone(await api<PhoneState>("/phone", method, body));
      setToken("");
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };
  const link = "text-muted-foreground hover:text-foreground cursor-pointer text-xs underline underline-offset-2 transition-colors";

  return (
    <section className="border-t pt-3">
      <div className="flex items-start justify-between gap-4">
        <span>
          Phone (Telegram)
          <span className="text-muted-foreground mt-0.5 block text-xs leading-relaxed">
            Give Ultron commands from your phone. Your messages, its answers and your reminders pass through Telegram, and whoever has
            the paired account can control this PC.
          </span>
        </span>
        {phone.ready ? <Switch checked={phone.on} disabled={busy} onCheckedChange={(on) => void change("PUT", { on })} aria-label="Phone" /> : null}
      </div>
      {!phone.ready ? (
        <form
          className="mt-2 flex flex-col gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            if (token.trim() && !busy) void change("PUT", { token });
          }}
        >
          <p className="text-muted-foreground text-xs leading-relaxed">
            In Telegram, write to <b>@BotFather</b>, send <b>/newbot</b> and choose a name. It gives you a token. Paste it here:
          </p>
          <div className="flex gap-2">
            <input
              type="password"
              autoComplete="off"
              value={token}
              onChange={(event) => setToken(event.target.value)}
              placeholder="Bot token"
              aria-label="Telegram bot token"
              className="border-foreground/15 focus-visible:border-foreground/40 rounded-control h-8 min-w-0 flex-1 border bg-transparent px-2 text-[13px] outline-none"
            />
            <Button type="submit" size="sm" disabled={busy || !token.trim()}>
              {busy ? "Checking…" : "Connect"}
            </Button>
          </div>
        </form>
      ) : (
        <div className="mt-2 text-xs leading-relaxed">
          {phone.paired ? (
            <p>
              Connected to {phone.name} through @{phone.bot}. Nobody else is answered.
            </p>
          ) : phone.on && phone.code ? (
            <p>
              Open <b>@{phone.bot}</b> in Telegram on your phone and send it this code: <b className="font-mono text-sm">{phone.code}</b>
            </p>
          ) : phone.on ? (
            <p>The code has run out.</p>
          ) : null}
          {phone.problem ? <p className="text-destructive">{phone.problem}</p> : null}
          <div className="mt-1 flex gap-3">
            {phone.on ? (
              <button type="button" className={link} onClick={() => void change("PUT", { pair: true })}>
                {phone.paired ? "Connect another phone" : "New code"}
              </button>
            ) : null}
            <button type="button" className={link} onClick={() => void change("DELETE")}>
              Remove
            </button>
          </div>
        </div>
      )}
    </section>
  );
}

export function Settings() {
  const { thinking, change } = useContext(ThinkingContext);
  return (
    <Popover>
      <PopoverTrigger
        render={
          <button
            type="button"
            aria-label="Settings"
            title="Settings"
            className="text-muted-foreground hover:text-foreground rounded-control grid size-7 place-items-center transition-colors"
          />
        }
      >
        <SettingsIcon className="size-3.5" />
      </PopoverTrigger>
      <PopoverContent align="end" className="max-h-[80vh] w-96 overflow-y-auto">
        <h2 className="text-sm font-medium">Settings</h2>
        <label className="flex cursor-pointer items-start justify-between gap-4">
          <span>
            Thinking button
            <span className="text-muted-foreground mt-0.5 block text-xs leading-relaxed">
              Adds a Thinking on/off button to the message box. Thinking can help with hard questions, but answers come later.
            </span>
          </span>
          <Switch checked={thinking.feature} onCheckedChange={(feature) => change({ feature })} aria-label="Thinking button" />
        </label>
        <WakeWord />
        <Phone />
        <FreeAccounts />
      </PopoverContent>
    </Popover>
  );
}

type Tool = { name: string; description: string; group: string; enabled: boolean };

/** Which tools Ultron may use. Off means the model never sees the tool. */
export function ToolPicker() {
  const [tools, setTools] = useState<Tool[]>([]);
  const [problem, setProblem] = useState<string>();
  const load = useCallback(() => {
    api<Tool[]>("/tools").then(setTools, (e) => setProblem(String(e)));
  }, []);
  useEffect(load, [load]);

  const on = tools.filter((t) => t.enabled).length;
  const groups = [...new Set(tools.map((t) => t.group))];
  const set = async (names: string[], enabled: boolean) => {
    setProblem(undefined);
    setTools((old) => old.map((t) => (names.includes(t.name) ? { ...t, enabled } : t)));
    try {
      for (const name of names) await api(`/tools/${name}`, "PUT", { enabled });
    } catch (error) {
      setProblem(error instanceof Error ? error.message : String(error));
      load();
    }
  };

  return (
    <Popover>
      <PopoverTrigger
        render={<Button variant="ghost" size="sm" className="text-muted-foreground hover:text-foreground rounded-control h-7 gap-1.5 text-[13px] font-normal" aria-label="Choose tools" />}
      >
        <WrenchIcon className="size-3.5" />
        {on === tools.length ? "All tools" : `${on} of ${tools.length} tools`}
      </PopoverTrigger>
      <PopoverContent side="top" align="start" className="max-h-96 w-80 overflow-y-auto p-0">
        {problem && <p className="text-destructive px-4 pt-3 text-xs">{problem}</p>}
        {groups.map((group) => {
          const mine = tools.filter((t) => t.group === group);
          const all = mine.every((t) => t.enabled);
          return (
            <section key={group} className="border-b px-4 py-3 last:border-b-0">
              <div className="mb-1 flex items-center justify-between">
                <h3 className="text-muted-foreground text-xs font-medium">{group}</h3>
                <button
                  type="button"
                  className="text-muted-foreground hover:text-foreground text-xs transition-colors"
                  onClick={() => void set(mine.map((t) => t.name), !all)}
                >
                  {all ? "Turn all off" : "Turn all on"}
                </button>
              </div>
              {mine.map((t) => (
                <label key={t.name} title={t.description} className="flex items-center justify-between gap-3 py-1 text-sm">
                  <span className="truncate">{t.name.replaceAll("_", " ")}</span>
                  <Switch checked={t.enabled} onCheckedChange={(v) => void set([t.name], v)} />
                </label>
              ))}
            </section>
          );
        })}
      </PopoverContent>
    </Popover>
  );
}
