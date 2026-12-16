import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { BrainIcon, SettingsIcon, WrenchIcon } from "lucide-react";
import { useAuiState } from "@assistant-ui/react";
import { toast } from "sonner";
import {
  ModelSelectorContent,
  ModelSelectorEmpty,
  ModelSelectorGroup,
  ModelSelectorItem,
  ModelSelectorList,
  ModelSelectorRoot,
  ModelSelectorSearch,
  ModelSelectorTrigger,
  type ModelOption,
} from "@/components/assistant-ui/elements/model-selector.aui";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Switch } from "@/components/ui/switch";
import { cn } from "@/lib/utils";
import { api, type ModelSlot } from "./api";

export const ModelContext = createContext<{
  model: ModelSlot | null;
  chooseModel: (slot: ModelSlot) => Promise<void>;
}>({ model: null, chooseModel: async () => {} });

const PAGE = 100;

type Thinking = { feature: boolean; on: boolean; always: string[] };
const NO_THINKING: Thinking = { feature: false, on: false, always: [] };

const ThinkingContext = createContext<{
  thinking: Thinking;
  change: (what: { feature?: boolean; on?: boolean }) => void;
}>({ thinking: NO_THINKING, change: () => {} });

/** Whether a model cannot answer without thinking. Same naming as src/thinking.rs. */
const alwaysThinks = (thinking: Thinking, model: string) =>
  thinking.always.includes(model.split("/").pop()!.toLowerCase().replace(/(:free|-free)$/, ""));

export function ThinkingProvider({ children }: { children: ReactNode }) {
  const [thinking, setThinking] = useState(NO_THINKING);
  const isRunning = useAuiState((s) => s.thread.isRunning);
  // An answer can show that a model refuses to stop thinking.
  useEffect(() => {
    if (!isRunning) void api<Thinking>("/thinking").then(setThinking, () => {});
  }, [isRunning]);
  const change = (what: { feature?: boolean; on?: boolean }) =>
    void api<Thinking>("/thinking", "PUT", what).then(setThinking, (e) => toast.error(String(e.message ?? e)));
  return <ThinkingContext.Provider value={{ thinking, change }}>{children}</ThinkingContext.Provider>;
}

/** In the message box, only if the feature is switched on in the settings. */
export function ThinkingToggle() {
  const { thinking, change } = useContext(ThinkingContext);
  const { model } = useContext(ModelContext);
  if (!thinking.feature) return null;
  const forced = !thinking.on && model !== null && alwaysThinks(thinking, model.model);
  return (
    <Button
      variant="ghost"
      size="sm"
      aria-pressed={thinking.on}
      onClick={() => change({ on: !thinking.on })}
      title={
        forced
          ? "This model cannot stop thinking completely, so it is told to keep it short."
          : thinking.on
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
      <PopoverContent align="end" className="w-80">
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
      </PopoverContent>
    </Popover>
  );
}

type Group = { id: string; name: string; locked: boolean; models: (ModelOption & { slot: ModelSlot; free: boolean })[] };

const key = (slot: ModelSlot) => `${slot.provider_id}::${slot.model}`;

const isFree = (provider: any, model: any) =>
  provider.id === "ollama" ||
  provider.is_local ||
  model.is_free === true ||
  /(:free|-free|\/free)$/i.test(model.id);

/** Every word typed must really be in the name; the list's own search is looser. */
const matches = (m: ModelOption, query: string) => {
  const text = [m.name, m.id, ...(m.keywords ?? [])].join(" ").toLowerCase();
  return query.toLowerCase().split(/\s+/).every((word) => text.includes(word));
};

/** Every model of every provider that is set up, free ones first. */
async function loadGroups(): Promise<Group[]> {
  const providers = await api<any[]>("/models");
  return providers
    .filter((p) => p.enabled !== false)
    .map((p) => {
      const locked = Boolean(p.require_api_key && !p.api_key && !p.is_local);
      const seen = new Set<string>([...(p.hidden_model_ids ?? []), ...(p.removed_model_ids ?? [])]);
      const models = [...(p.models ?? []), ...(p.extra_models ?? []), ...(p.discovered_models ?? [])]
        .filter((m) => m?.id && !seen.has(m.id) && seen.add(m.id))
        .map((m) => {
          const slot = { provider_id: p.id, model: m.id };
          const free = isFree(p, m);
          return {
            id: key(slot),
            name: m.name || m.id,
            description: free ? `Free · ${m.id}` : m.id,
            keywords: [m.id, p.name ?? p.id, ...(free ? ["free"] : [])],
            disabled: locked,
            slot,
            free,
          };
        })
        .sort((a, b) => Number(b.free) - Number(a.free));
      return { id: p.id, name: p.name ?? p.id, locked, models };
    })
    .filter((g) => g.models.length > 0)
    .sort((a, b) => Number(a.locked) - Number(b.locked));
}

export function ModelPicker() {
  const { model, chooseModel } = useContext(ModelContext);
  const [groups, setGroups] = useState<Group[]>([]);
  const [fallback, setFallback] = useState<ModelSlot | null>(null);
  const [only, setOnly] = useState<string>("free");
  const [query, setQuery] = useState("");
  // Over a thousand models: draw the first hundred, and more while scrolling.
  const [limit, setLimit] = useState(PAGE);
  useEffect(() => setLimit(PAGE), [only, query]);

  const load = useCallback(() => {
    void loadGroups().then(setGroups).catch(() => {});
    void api("/models/active").then((a) => setFallback(a.active_llm)).catch(() => {});
  }, []);
  useEffect(load, [load]);

  const slot = model ?? fallback;
  const models = useMemo(() => {
    const all = groups.flatMap((g) => g.models);
    // A model the provider no longer lists is still shown by name.
    if (slot && !all.some((m) => m.id === key(slot)))
      all.push({ id: key(slot), name: slot.model, description: slot.model, keywords: [], disabled: false, slot, free: false });
    return all;
  }, [groups, slot]);

  const shown = groups
    .filter((g) => only === "all" || only === "free" || g.id === only)
    .map((g) => ({ ...g, models: g.models.filter((m) => (only !== "free" || m.free) && matches(m, query)) }))
    .filter((g) => g.models.length);
  let room = limit;
  const drawn = shown
    .map((g) => {
      const models = g.models.slice(0, Math.max(0, room));
      room -= models.length;
      return { ...g, models };
    })
    .filter((g) => g.models.length);
  const total = groups.reduce((n, g) => n + g.models.length, 0);
  const tabs = [
    { id: "all", name: `All ${total}` },
    { id: "free", name: `Free ${groups.reduce((n, g) => n + g.models.filter((m) => m.free).length, 0)}` },
    ...groups.map((g) => ({ id: g.id, name: `${g.name} ${g.models.length}` })),
  ];

  return (
    <ModelSelectorRoot
      models={models}
      {...(slot ? { value: key(slot) } : {})}
      onOpenChange={() => setQuery("")}
      onValueChange={(id) => {
        const found = models.find((m) => m.id === id);
        if (!found) return;
        setFallback(found.slot);
        void chooseModel(found.slot).catch(load);
      }}
    >
      <ModelSelectorTrigger variant="ghost" size="sm" className="text-muted-foreground hover:text-foreground rounded-control h-7 max-w-56 min-w-0 text-[13px] font-normal" aria-label="Choose a model" />
      <ModelSelectorContent searchable side="top" className="w-96">
        <ModelSelectorSearch autoFocus placeholder={`Search ${total} models...`} value={query} onValueChange={setQuery} />
        <div className="flex flex-wrap gap-1 border-b p-2">
          {tabs.map((t) => (
            <button
              key={t.id}
              type="button"
              aria-pressed={only === t.id}
              onClick={() => setOnly(t.id)}
              className={cn(
                "text-muted-foreground hover:bg-muted hover:text-foreground rounded-md px-2 py-1 text-xs transition-colors",
                only === t.id && "bg-accent text-accent-foreground font-medium",
              )}
            >
              {t.name}
            </button>
          ))}
        </div>
        <ModelSelectorList
          key={`${only} ${query}`}
          onScroll={(e) => {
            const box = e.currentTarget;
            if (room <= 0 && box.scrollHeight - box.scrollTop - box.clientHeight < 300) setLimit(limit + PAGE);
          }}
        >
          <ModelSelectorEmpty />
          {drawn.map((g) => (
            <ModelSelectorGroup key={g.id} heading={g.locked ? `${g.name} (add an API key to use)` : g.name}>
              {g.models.map((m) => (
                <ModelSelectorItem key={m.id} model={m} />
              ))}
            </ModelSelectorGroup>
          ))}
        </ModelSelectorList>
      </ModelSelectorContent>
    </ModelSelectorRoot>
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
