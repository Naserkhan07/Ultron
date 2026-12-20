import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ExportedMessageRepository,
  useExternalStoreRuntime,
  type AppendMessage,
  type AttachmentAdapter,
  type MessageTiming,
  type ThreadMessage,
} from "@assistant-ui/react";
import { api, type Approval, type Chat, type Item } from "./api";
import { isScreenCapture, QUOTED, SPOKEN, toThread } from "./messages";
import { dictation, speech } from "./speech";

/** Uploaded files: the attachment's id to the part the agent expects. */
const uploads = new Map<string, any>();

const attachments: AttachmentAdapter = {
  accept: "*",
  async add({ file }) {
    return {
      id: crypto.randomUUID(),
      type: file.type.startsWith("image/") ? "image" : "file",
      name: file.name,
      contentType: file.type,
      file,
      status: { type: "requires-action", reason: "composer-send" },
    };
  },
  async send(attachment, options) {
    const form = new FormData();
    form.append("file", attachment.file);
    const reply = await fetch("/api/console/upload", { method: "POST", body: form, signal: options?.signal });
    const body = await reply.json();
    if (!reply.ok) throw new Error(body.detail);
    const kind = attachment.file.type.split("/")[0]!;
    const key = { image: "image_url", video: "video_url", audio: "data" }[kind];
    uploads.set(attachment.id, {
      type: key ? kind : "file",
      [key ?? "file_url"]: body.url,
      filename: body.file_name,
    });
    return { ...attachment, status: { type: "complete" }, content: [] };
  },
  async remove(attachment) {
    uploads.delete(attachment.id);
  },
};

const entry = (type: string, role: string, text: string): Item => ({
  id: `local-${crypto.randomUUID()}`,
  type,
  role,
  content: [{ type: "text", text }],
});

/** A row of the chat list, with its date and pin. */
const row = <S extends "regular" | "archived">(c: Chat, status: S) => ({
  status,
  id: c.id,
  title: c.name,
  custom: { updatedAt: c.updated_at, ...(c.pinned ? { pinned: "true" } : {}) },
});

/** The text typed, led by the passage it replies to, if one was selected. */
const withQuote = (message: AppendMessage) => {
  const text = message.content.map((c) => (c.type === "text" ? c.text : "")).join("");
  const quote = (message.metadata?.custom as any)?.quote?.text as string | undefined;
  return quote ? `${quote.split("\n").map((l) => `> ${l}`).join("\n")}\n\n${text}` : text;
};

/** Apply one event of the agent's stream to the entries shown. */
function apply(items: Item[], event: any): Item[] {
  if (event.object === "message") {
    const at = items.findIndex((i) => i.id === event.id);
    return at < 0 ? [...items, event] : items.with(at, event);
  }
  if (event.object === "content" && event.msg_id) {
    const at = items.findIndex((i) => i.id === event.msg_id);
    if (at < 0) return items;
    const item = items[at]!;
    const before = event.delta ? (item.content[0]?.text ?? "") : "";
    const part = event.type === "text" ? { type: "text", text: before + event.text } : event;
    return items.with(at, { ...item, content: [part] });
  }
  return items;
}

export function useUltron() {
  const [chats, setChats] = useState<Chat[]>([]);
  const [chatId, setChatId] = useState<string>();
  const [items, setItems] = useState<Item[]>([]);
  const [running, setRunning] = useState(false);
  const [loading, setLoading] = useState(true);
  const [opening, setOpening] = useState(false);
  const [online, setOnline] = useState(true);
  // Opens the connection to the model that answers next.
  useEffect(() => void api("/models/active").catch(() => {}), []);
  const [approvals, setApprovals] = useState<Approval[]>([]);
  // How long each answer given since the window opened took.
  const [timings, setTimings] = useState<Record<string, MessageTiming>>({});
  // The chat on screen. A stream of a chat that was left must not draw here.
  const shown = useRef<string | undefined>(undefined);
  const reader = useRef<AbortController | undefined>(undefined);

  const refresh = useCallback(async () => {
    try {
      const list = await api<Chat[]>("/chats");
      setChats(list);
      setOnline(true);
      return list;
    } catch {
      setOnline(false);
      return [];
    }
  }, []);

  useEffect(() => {
    void refresh().finally(() => setLoading(false));
    const timer = setInterval(refresh, 10_000);
    return () => clearInterval(timer);
  }, [refresh]);

  const current = chats.find((c) => c.id === chatId);

  // Requests for approval, only while this chat is at work.
  const session = current?.session_id;
  useEffect(() => {
    if (!running || !session) return setApprovals([]);
    let live = true;
    const look = async () => {
      const found = await api(`/approval/list?session_id=${encodeURIComponent(session)}`).catch(() => undefined);
      if (live && found)
        setApprovals((old) => {
          const next: Approval[] = found.pending_approvals;
          const same = old.length === next.length && old.every((a, i) => a.request_id === next[i]!.request_id);
          return same ? old : next;
        });
    };
    void look();
    const timer = setInterval(look, 600);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [running, session]);

  const follow = useCallback(
    async (chat: string, body: object) => {
      reader.current?.abort();
      const control = new AbortController();
      reader.current = control;
      setRunning(true);
      const draw = (change: (items: Item[]) => Item[]) => {
        if (shown.current === chat && !control.signal.aborted) setItems(change);
      };
      let failed: string | undefined;
      const began = Date.now();
      let answer: string | undefined;
      let first: number | undefined;
      let chunks = 0;
      try {
        const reply = await fetch("/api/console/chat", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ user_id: "default", channel: "console", ...body }),
          signal: control.signal,
        });
        if (!reply.ok) throw new Error((await reply.json().catch(() => null))?.detail ?? `The agent answered ${reply.status}`);
        const stream = reply.body!.pipeThrough(new TextDecoderStream()).getReader();
        let rest = "";
        for (;;) {
          const { done, value } = await stream.read();
          if (done) break;
          const lines = (rest + value).split("\n");
          rest = lines.pop()!;
          const events = lines.filter((l) => l.startsWith("data:")).map((l) => JSON.parse(l.slice(5)));
          if (!events.length) continue;
          for (const event of events) {
            if (event.object === "message" && event.role !== "user") answer ??= event.id;
            if (event.object === "content" && event.delta) {
              chunks++;
              first ??= Date.now() - began;
            }
            if (event.object !== "response") continue;
            if (event.status === "failed") failed = event.error?.message ?? "The model failed.";
            // The message typed here gets the id the agent gave it.
            const id = event.metadata?.initial_user_message_id;
            if (id)
              draw((old) => {
                const at = old.findLastIndex((i) => i.role === "user" && !isScreenCapture(i));
                return at >= 0 && old[at]!.id.startsWith("local-") ? old.with(at, { ...old[at]!, id }) : old;
              });
          }
          draw((old) => events.reduce(apply, old));
        }
      } catch (error) {
        if (control.signal.aborted) return;
        // The browser's own words for a lost connection say nothing useful.
        failed =
          error instanceof TypeError
            ? "Ultron stopped in the middle of this and is starting again. Wait a few seconds, then send your message once more."
            : error instanceof Error
              ? error.message
              : String(error);
      }
      if (control.signal.aborted) return;
      if (answer && !failed && !("reconnect" in body)) {
        const timing = {
          streamStartTime: began,
          totalStreamTime: Date.now() - began,
          totalChunks: chunks,
          toolCallCount: 0,
          ...(first === undefined ? {} : { firstTokenTime: first }),
        };
        setTimings((old) => ({ ...old, [answer!]: timing }));
      }
      if (failed) draw((old) => [...old, entry("error", "assistant", failed)]);
      if (shown.current === chat) setRunning(false);
      void refresh();
    },
    [refresh],
  );

  const open = useCallback(
    async (id: string) => {
      reader.current?.abort();
      shown.current = id;
      setChatId(id);
      setItems([]);
      setRunning(false);
      setOpening(true);
      try {
        const chat = await api(`/chats/${id}/messages`);
        if (shown.current !== id) return;
        setItems(chat.messages);
        // Still answering, perhaps since before this page was opened.
        if (chat.status === "running") void follow(id, { session_id: id, reconnect: true });
      } catch (error) {
        if (shown.current === id) setItems([entry("error", "assistant", String(error))]);
      } finally {
        if (shown.current === id) setOpening(false);
      }
    },
    [follow],
  );

  const startNew = useCallback(() => {
    reader.current?.abort();
    shown.current = undefined;
    setChatId(undefined);
    setItems([]);
    setRunning(false);
    setOpening(false);
  }, []);

  const send = useCallback(
    async (text: string, parts: any[]) => {
      let chat = current;
      if (!chat) {
        chat = await api<Chat>("/chats", "POST", {
          session_id: `web-${crypto.randomUUID()}`,
          // A title without the quoted passage, and with commands as they were typed.
          name: text.replace(QUOTED, "$2").replace(SPOKEN, "").replace(/:command\[([^\]]*)\]\{[^}]*\}/g, "$1").trim().slice(0, 40),
        });
        shown.current = chat.id;
        setChats((old) => [chat!, ...old]);
        setChatId(chat.id);
      }
      const mine = entry("message", "user", text);
      mine.content.push(...parts);
      setItems((old) => [...old.filter((i) => i.type !== "error"), mine]);
      void follow(chat.id, {
        session_id: chat.session_id,
        input: [{ role: "user", type: "message", content: [{ type: "text", text }, ...parts] }],
      });
    },
    [current, follow],
  );

  /** Forget a message and what follows, here and in the agent. */
  const rewind = useCallback(
    async (messageId: string) => {
      const at = items.findIndex((i) => i.id === messageId);
      if (!chatId || at < 0) return;
      if (!messageId.startsWith("local-")) await api(`/chats/${chatId}/rewind`, "POST", { message_id: messageId });
      setItems(items.slice(0, at));
    },
    [chatId, items],
  );

  /** Forget the last user message and any partial reply so Voice Mode can extend it. */
  const rewindLastUser = useCallback(async () => {
    const at = items.findLastIndex((i) => i.role === "user" && !isScreenCapture(i));
    if (!chatId || at < 0) return;
    const target = items[at]!;
    if (!target.id.startsWith("local-")) await api(`/chats/${chatId}/rewind`, "POST", { message_id: target.id });
    setItems((old) => {
      const idx = old.findLastIndex((i) => i.id === target.id);
      return idx >= 0 ? old.slice(0, idx) : old;
    });
  }, [chatId, items]);
  const read = (message: AppendMessage) => ({
    text: withQuote(message),
    parts: (message.attachments ?? []).map((a) => uploads.get(a.id)).filter(Boolean),
  });

  const messages = useMemo(() => toThread(items, running, approvals, timings), [items, running, approvals, timings]);

  // The agent keeps one line of messages, so the interface is given the whole
  // of it each time and never offers older versions that are gone.
  const messageRepository = useMemo(() => ExportedMessageRepository.fromArray(messages), [messages]);

  const answerApproval = async (id: string, approved: boolean) => {
    await api(`/approval/${approved ? "approve" : "deny"}`, "POST", { request_id: id, session_id: session });
    setApprovals((old) => old.filter((a) => a.request_id !== id));
  };

  const list = (archived: boolean) => chats.filter((c) => c.archived === archived);
  const runtime = useExternalStoreRuntime<ThreadMessage>({
    messageRepository,
    isRunning: running,
    isLoading: opening,
    onNew: async (message) => {
      const { text, parts } = read(message);
      await send(text, parts);
    },
    onEdit: async (message) => {
      // The edited message is the one after its parent.
      const at = messages.findIndex((m) => m.id === message.parentId);
      const old = messages[at + 1];
      if (!old?.id) return;
      const kept = items.find((i) => i.id === old.id)?.content.filter((c) => c.type !== "text") ?? [];
      await rewind(old.id);
      const { text, parts } = read(message);
      // The passage it replied to is not in the edit box, so put it back.
      const saved = items.find((i) => i.id === old.id)?.content.find((c) => c.type === "text")?.text ?? "";
      await send((QUOTED.exec(saved)?.[1] ?? "") + text, [...kept, ...parts]);
    },
    onReload: async (parentId) => {
      const asked = items.find((i) => i.id === parentId);
      if (!asked) return;
      await rewind(asked.id);
      await send(
        asked.content.filter((c) => c.type === "text").map((c) => c.text).join(""),
        asked.content.filter((c) => c.type !== "text"),
      );
    },
    onCancel: async () => {
      if (chatId) await api(`/console/chat/stop?chat_id=${chatId}`, "POST");
    },
    onRespondToToolApproval: ({ approvalId, approved }) => answerApproval(approvalId, approved),
    adapters: {
      attachments,
      speech,
      dictation,
      threadList: {
        threadId: chatId,
        isLoading: loading,
        threads: list(false).map((c) => row(c, "regular")),
        archivedThreads: list(true).map((c) => row(c, "archived")),
        onSwitchToNewThread: startNew,
        onSwitchToThread: open,
        onRename: async (id, name) => {
          await api(`/chats/${id}`, "PUT", { name });
          await refresh();
        },
        onUpdateCustom: async (id, custom) => {
          await api(`/chats/${id}`, "PUT", { pinned: custom?.pinned === "true" });
          await refresh();
        },
        onArchive: async (id) => {
          await api(`/chats/${id}`, "PUT", { archived: true });
          if (id === chatId) startNew();
          await refresh();
        },
        onUnarchive: async (id) => {
          await api(`/chats/${id}`, "PUT", { archived: false });
          await refresh();
        },
        onDelete: async (id) => {
          await api(`/chats/${id}`, "DELETE");
          if (id === chatId) startNew();
          await refresh();
        },
      },
    },
  });

  /** Open a chat by its id, also one another window has just made. */
  const openChat = useCallback((id: string) => void refresh().then(() => open(id)), [refresh, open]);

  return { runtime, online, approvals, answerApproval, chatId, openChat, rewindLastUser };
}
