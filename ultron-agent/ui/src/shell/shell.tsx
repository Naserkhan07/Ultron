"use client";

import { useAui, useAuiState } from "@assistant-ui/react";
import { Menu } from "@base-ui/react/menu";
import {
  AudioLinesIcon,
  EarIcon,
  MoonIcon,
  MoreHorizontalIcon,
  PanelLeftIcon,
  SunIcon,
} from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { toast } from "sonner";
import { ThreadRenameInput } from "./thread-rename-input";
import { useDemoThreadListGroups } from "./thread-list-groups";
import {
  threadCommands,
  getThreadShortcut,
  type ThreadCommand,
} from "./thread-shortcuts";
import { Sheet, SheetContent, SheetTitle } from "@/components/ui/sheet";
import { cn } from "@/lib/utils";
import { Sidebar } from "./sidebar";
import { menuContentClass, menuItemClass } from "./styles";
import { Thread } from "./thread";
import { VoicePage } from "../voice/voice-page";
import { takeCall } from "../voice/wake";
import { DayPage } from "./day";
import type { Approval } from "../api";
import { Settings } from "../controls";
import { canFloat } from "../desktop-window";

const SIDEBAR_REGION_ID = "ultron-sidebar";

export function Shell({
  online,
  approvals,
  answerApproval,
  onReplaceTurn,
  chatId,
  listening,
}: {
  online: boolean;
  /** Waiting for "Hey Ultron". */
  listening: boolean;
  chatId: string | undefined;
  approvals: Approval[];
  answerApproval: (id: string, approved: boolean) => Promise<void>;
  onReplaceTurn?: () => Promise<void>;
}): ReactNode {
  const rootRef = useRef<HTMLDivElement>(null);
  const [page, setPage] = useState<"chat" | "voice" | "day">("chat");
  const voice = page === "voice";
  const setVoice = (on: boolean) => setPage(on ? "voice" : "chat");
  const [called, setCalled] = useState<ReturnType<typeof takeCall>>();
  useEffect(() => {
    const open = () => {
      setCalled(takeCall());
      setPage("voice");
    };
    window.addEventListener("ultron:voice", open);
    return () => window.removeEventListener("ultron:voice", open);
  }, []);
  useEffect(() => {
    if (!voice) setCalled(undefined);
  }, [voice]);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [dark, setDark] = useState(document.documentElement.classList.contains("dark"));
  const toggleTheme = () => {
    document.documentElement.classList.toggle("dark", !dark);
    localStorage.setItem("ultron-theme", dark ? "light" : "dark");
    setDark(!dark);
  };
  const [mobileSidebarOpen, setMobileSidebarOpen] = useState(false);
  const aui = useAui();
  const { orderedThreadIds } = useDemoThreadListGroups();
  const [renaming, setRenaming] = useState<{
    id: string;
    title: string;
  } | null>(null);
  const pendingMobileAction = useRef<typeof renaming | "composer">(null);
  const onMobileSidebarOpenChange = (open: boolean) => {
    if (open) pendingMobileAction.current = null;
    setMobileSidebarOpen(open);
  };
  const focusComposer = () =>
    rootRef.current
      ?.querySelector<HTMLTextAreaElement>("[data-composer-input]")
      ?.focus();
  const mainThreadId = useAuiState((s) => s.threads.mainThreadId);
  if (renaming && renaming.id !== mainThreadId) setRenaming(null);
  const persisted = useAuiState((s) =>
    s.threads.threadItems.some(
      (item) => item.id === s.threads.mainThreadId && item.status !== "new",
    ),
  );
  const runCommand = (command: ThreadCommand) => {
    if (command === "sidebar") {
      if (window.matchMedia("(max-width: 767px)").matches)
        onMobileSidebarOpenChange(!mobileSidebarOpen);
      else setSidebarCollapsed(!sidebarCollapsed);
      return;
    }
    if (command === "float") {
      setMobileSidebarOpen(false);
      setVoice(false);
      if (canFloat) window.dispatchEvent(new Event("ultron:toggle"));
      else toast.info("This works in the Ultron window, not in a browser.");
      return;
    }
    if (command === "voice") {
      setMobileSidebarOpen(false);
      setVoice(!voice);
      return;
    }
    if (command === "composer") {
      setVoice(false);
      if (mobileSidebarOpen) {
        pendingMobileAction.current = "composer";
        setMobileSidebarOpen(false);
      } else requestAnimationFrame(focusComposer);
      return;
    }
    const state = aui.threads.getState();
    const item = state.threadItems.find(
      (item) => item.id === state.mainThreadId,
    );
    if (command === "rename") {
      if (item && item.status !== "new") {
        const target = { id: item.id, title: item.title ?? "" };
        if (mobileSidebarOpen) {
          pendingMobileAction.current = target;
          setMobileSidebarOpen(false);
        } else setRenaming(target);
      }
      return;
    }
    void Promise.resolve()
      .then(() => {
        if (command === "new") {
          setMobileSidebarOpen(false);
          setVoice(false);
          return aui.threads.switchToNewThread();
        }
        if (command === "previous" || command === "next") {
          const index = orderedThreadIds.indexOf(state.mainThreadId);
          const next =
            index < 0
              ? command === "next"
                ? 0
                : orderedThreadIds.length - 1
              : index + (command === "next" ? 1 : -1);
          const id = orderedThreadIds[next];
          if (id) {
            setMobileSidebarOpen(false);
            setVoice(false);
            return aui.threads.switchToThread(id);
          }
          return;
        }
        if (!item || item.status === "new") return;
        const client = aui.threads.item({ id: item.id });
        if (command === "archive")
          return item.status === "archived"
            ? client.unarchive()
            : client.archive();
        if (command === "pin") {
          const { pinned, ...custom } = item.custom ?? {};
          return client.updateCustom(
            pinned === "true" ? custom : { ...custom, pinned: "true" },
          );
        }
      })
      .catch(() =>
        toast.error("Could not update the thread. Please try again."),
      );
  };

  return (
    <div
      ref={rootRef}
      onKeyDown={(event) => {
        const command = getThreadShortcut(event.nativeEvent);
        if (!command) return;
        event.preventDefault();
        runCommand(command);
      }}
      className={cn(
        "bg-background grid h-full grid-rows-[3rem_minmax(0,1fr)]",
        sidebarCollapsed
          ? "md:grid-cols-[minmax(0,1fr)]"
          : "md:grid-cols-[15rem_minmax(0,1fr)]",
      )}
    >
      <div
        className={cn(
          "border-foreground/10 bg-foreground/[0.025] dark:bg-foreground/[0.04] hidden h-12 items-center gap-2 border-r border-b px-4",
          !sidebarCollapsed && "md:flex",
        )}
      >
        <img src="/ultron.svg" alt="" className="size-4" />
        <span className="text-[13px] font-medium">Ultron</span>
        <button
          type="button"
          onClick={() => setSidebarCollapsed(true)}
          aria-label="Collapse threads"
          aria-expanded
          aria-controls={SIDEBAR_REGION_ID}
          className="text-muted-foreground hover:text-foreground rounded-control ms-auto -me-1.5 grid size-7 shrink-0 place-items-center transition-colors"
        >
          <PanelLeftIcon className="size-4" />
        </button>
      </div>
      <div className="border-foreground/10 flex h-12 min-w-0 items-center gap-2 border-b px-4 md:px-5">
        <button
          type="button"
          onClick={() => onMobileSidebarOpenChange(true)}
          aria-label="Open threads"
          className="text-muted-foreground hover:text-foreground rounded-control -ms-1.5 grid size-7 shrink-0 place-items-center transition-colors md:hidden"
        >
          <PanelLeftIcon className="size-4" />
        </button>
        {/* The collapse control lives in the sidebar header, so bringing the
            sidebar back needs a control the sidebar does not own. */}
        {sidebarCollapsed ? (
          <button
            type="button"
            onClick={() => setSidebarCollapsed(false)}
            aria-label="Show threads"
            aria-expanded={false}
            aria-controls={SIDEBAR_REGION_ID}
            className="text-muted-foreground hover:text-foreground rounded-control -ms-1.5 hidden size-7 shrink-0 place-items-center transition-colors md:grid"
          >
            <PanelLeftIcon className="size-4" />
          </button>
        ) : null}
        {renaming && renaming.id === mainThreadId ? (
          <div className="max-w-sm min-w-0 flex-1">
            <ThreadRenameInput
              key={renaming.id}
              title={renaming.title}
              onRename={(title) =>
                aui.threads.item({ id: renaming.id }).rename(title)
              }
              onDone={(restoreFocus) => {
                setRenaming(null);
                if (restoreFocus)
                  rootRef.current
                    ?.querySelector<HTMLButtonElement>(
                      '[aria-label="Chat options"]',
                    )
                    ?.focus();
              }}
            />
          </div>
        ) : (
          <ThreadTitle />
        )}
        <div className="-me-1.5 ml-auto flex shrink-0 items-center gap-1.5">
          {listening ? (
            <span role="status" title="The microphone is on. Nothing leaves this PC, and only what follows &quot;Hey Ultron&quot; is used." className="text-muted-foreground mr-1 flex items-center gap-1 text-xs">
              <EarIcon className="size-3.5 text-emerald-500" /> Say “Hey Ultron”
            </span>
          ) : null}
          <DemoMenu
            onCommand={runCommand}
            persisted={persisted}
          />
          <button
            type="button"
            onClick={() => runCommand(canFloat ? "float" : "voice")}
            aria-label={canFloat ? "Float over other apps" : "Voice Mode"}
            aria-pressed={canFloat ? undefined : voice}
            title={canFloat ? "Floating Ultron (Ctrl+Shift+Space)" : "Voice Mode (Alt+Shift+V)"}
            className="text-muted-foreground hover:text-foreground aria-pressed:text-foreground rounded-control grid size-7 place-items-center transition-colors"
          >
            <AudioLinesIcon className="size-3.5" />
          </button>
          <Settings />
          <button
            type="button"
            onClick={toggleTheme}
            aria-label={dark ? "Light theme" : "Dark theme"}
            className="text-muted-foreground hover:text-foreground rounded-control grid size-7 place-items-center transition-colors"
          >
            {dark ? <SunIcon className="size-3.5" /> : <MoonIcon className="size-3.5" />}
          </button>
        </div>
      </div>
      <div
        id={SIDEBAR_REGION_ID}
        className={cn(
          "border-foreground/10 bg-foreground/[0.025] dark:bg-foreground/[0.04] hidden min-h-0 flex-col overflow-hidden border-r p-3",
          !sidebarCollapsed && "md:flex",
        )}
      >
        <Sidebar online={online} page={page} onVoice={() => setVoice(true)} onDay={() => setPage("day")} onNavigate={() => setVoice(false)} />
      </div>
      <div
        className="min-h-0 min-w-0"
        style={{ ["--thread-max-width" as string]: "42rem" }}
      >
        {voice ? (
          <VoicePage
            first={called?.text || undefined}
            onQuiet={called ? () => setVoice(false) : undefined}
            onFloat={
              canFloat
                ? () => {
                    setVoice(false);
                    window.dispatchEvent(new Event("ultron:toggle"));
                  }
                : undefined
            }
            approvals={approvals} answerApproval={answerApproval} onReplaceTurn={onReplaceTurn} onClose={() => setVoice(false)} />
        ) : page === "day" ? (
          <DayPage />
        ) : (
          <Thread />
        )}
      </div>
      <Sheet
        open={mobileSidebarOpen}
        onOpenChange={onMobileSidebarOpenChange}
        onOpenChangeComplete={(open) => {
          if (open) return;
          if (pendingMobileAction.current === "composer") focusComposer();
          else if (pendingMobileAction.current)
            setRenaming(pendingMobileAction.current);
        }}
      >
        <SheetContent
          side="left"
          className="bg-background w-72 overflow-hidden p-3 pt-12"
          finalFocus={() => pendingMobileAction.current === null}
          onKeyDownCapture={(event) => {
            if (getThreadShortcut(event.nativeEvent) !== "composer") return;
            event.preventDefault();
            event.stopPropagation();
            runCommand("composer");
          }}
        >
          <SheetTitle className="sr-only">Threads</SheetTitle>
          <Sidebar
            online={online}
            page={page}
            onDay={() => {
              setMobileSidebarOpen(false);
              setPage("day");
            }}
            onVoice={() => {
              setMobileSidebarOpen(false);
              setVoice(true);
            }}
            onNavigate={() => {
              setMobileSidebarOpen(false);
              setVoice(false);
            }}
          />
        </SheetContent>
      </Sheet>
    </div>
  );
}

function ThreadTitle(): ReactNode {
  const title = useAuiState(
    (s) =>
      s.threads.threadItems.find((t) => t.id === s.threads.mainThreadId)?.title,
  );

  return (
    <span className="min-w-0 truncate text-[13px] font-medium">
      {title || "New chat"}
    </span>
  );
}

function DemoMenu({
  onCommand,
  persisted,
}: {
  onCommand: (command: ThreadCommand) => void;
  persisted: boolean;
}): ReactNode {
  const pendingCommand = useRef<ThreadCommand | null>(null);
  return (
    <Menu.Root
      onOpenChange={(open) => {
        if (open) pendingCommand.current = null;
      }}
      onOpenChangeComplete={(open) => {
        if (open || !pendingCommand.current) return;
        onCommand(pendingCommand.current);
      }}
    >
      <Menu.Trigger
        aria-label="Chat options"
        render={
          <button
            type="button"
            className="text-muted-foreground hover:text-foreground rounded-control data-[popup-open]:text-foreground grid size-7 place-items-center transition-colors"
          />
        }
      >
        <MoreHorizontalIcon className="size-4" />
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Positioner
          className="isolate z-50 outline-none"
          side="bottom"
          align="end"
          sideOffset={6}
        >
          <Menu.Popup
            className={menuContentClass}
            finalFocus={() =>
              pendingCommand.current !== "rename" &&
              pendingCommand.current !== "composer"
            }
          >
            {threadCommands.map((command) => (
              <Menu.Item
                key={command.id}
                className={cn(menuItemClass, "justify-between gap-6")}
                disabled={
                  !persisted &&
                  ["rename", "archive", "pin"].includes(command.id)
                }
                onClick={() => {
                  pendingCommand.current = command.id;
                }}
              >
                <span>{command.label}</span>
                <kbd className="text-muted-foreground font-mono text-[12px]">
                  {command.shortcut}
                </kbd>
              </Menu.Item>
            ))}
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  );
}
