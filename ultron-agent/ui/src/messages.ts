import type { MessageTiming, ThreadMessageLike } from "@assistant-ui/react";
import type { Approval, Item } from "./api";

type Part = Exclude<ThreadMessageLike["content"], string>[number];

const PICTURES = /\.(png|jpe?g|gif|webp)$/i;

const textOf = (item: Item) =>
  item.content.filter((c) => c.type === "text").map((c) => c.text ?? "").join("");

/** Where an attachment is saved, whatever its type. */
const place = (c: any): string => c.image_url ?? c.video_url ?? c.data ?? c.file_url ?? "";

const preview = (path: string) => `/api/files/preview/${encodeURIComponent(path)}`;

function parse(json: string): any {
  try {
    const value = JSON.parse(json || "{}");
    return value && typeof value === "object" && !Array.isArray(value) ? value : {};
  } catch {
    return {};
  }
}

const created = (item: Item) => {
  const at = item.metadata?.timestamp;
  return at ? { createdAt: new Date(at) } : {};
};

/** Whether an item is an internal screen capture sent to the model mid-turn. */
export const isScreenCapture = (item: Item) =>
  item.metadata?.screen === true || item.content.some((c) => c?.screen === true);
/** A passage replied to is saved as "> " lines in front of the text. */
export const QUOTED = /^((?:> .*\n)+\n)([\s\S]+)$/;

/** Marks what was said in voice mode, so the answer is made for listening. */
export const SPOKEN = ":command[/voice]{name=voice} ";

function userMessage(item: Item): ThreadMessageLike {
  const attachments = item.content
    .filter((c) => c.type !== "text" && typeof place(c) === "string" && place(c))
    .map((c, i) => {
      const name = c.filename ?? "file";
      const picture = c.type === "image" && PICTURES.test(name);
      return {
        id: `${item.id}-${i}`,
        type: picture ? ("image" as const) : ("file" as const),
        name,
        contentType: "",
        status: { type: "complete" as const },
        content: picture ? [{ type: "image" as const, image: preview(place(c)) }] : [],
      };
    });
  const [, quoted, rest] = textOf(item).match(QUOTED) ?? [];
  const quote = quoted?.replace(/^> /gm, "").trim();
  return {
    id: item.id,
    role: "user",
    content: [{ type: "text", text: (rest ?? textOf(item)).replace(SPOKEN, "") }],
    ...(quote ? { metadata: { custom: { quote: { text: quote, messageId: "" } } } } : {}),
    attachments,
    ...created(item),
  };
}

/**
 * The agent keeps reasoning, replies, tool calls and tool results as separate
 * entries. The interface shows everything between two user messages as one
 * answer, with each result inside its call.
 */
export function toThread(
  items: Item[],
  running: boolean,
  approvals: Approval[],
  timings: Record<string, MessageTiming> = {},
): ThreadMessageLike[] {
  const out: ThreadMessageLike[] = [];
  const waiting = [...approvals];
  let answer: { id: string; parts: Part[]; error?: string } | null = null;

  const close = (last: boolean) => {
    if (!answer) return;
    const asks = answer.parts.some((p: any) => p.type === "tool-call" && p.approval);
    out.push({
      id: answer.id,
      role: "assistant",
      content: answer.parts,
      status: answer.error
        ? { type: "incomplete", reason: "error", error: answer.error }
        : last && running
          ? asks
            ? { type: "requires-action", reason: "tool-calls" }
            : { type: "running" }
          : { type: "complete", reason: "stop" },
      ...(timings[answer.id] ? { metadata: { timing: timings[answer.id]! } } : {}),
    });
    answer = null;
  };

  for (const item of items) {
    if (isScreenCapture(item)) continue;
    if (item.role === "user") {
      close(false);
      out.push(userMessage(item));
      continue;
    }
    answer ??= { id: item.id, parts: [] };
    const data = item.content[0]?.data;
    switch (item.type) {
      case "reasoning":
        answer.parts.push({ type: "reasoning", text: textOf(item) });
        break;
      case "plugin_call": {
        if (!data) break;
        answer.parts.push({
          type: "tool-call",
          toolCallId: data.call_id,
          toolName: data.name,
          args: parse(data.arguments),
          argsText: data.arguments || "{}",
        });
        break;
      }
      case "plugin_call_output": {
        const at = answer.parts.findLastIndex((p: any) => p.type === "tool-call" && p.toolCallId === data?.call_id);
        if (at >= 0)
          answer.parts[at] = { ...(answer.parts[at] as any), result: data.output, isError: data.state === "error" };
        break;
      }
      case "error":
        answer.error = textOf(item);
        break;
      default:
        answer.parts.push({ type: "text", text: textOf(item) });
    }
  }

  // Calls run one after another, so a request belongs to the first call of
  // that tool which has no result yet.
  if (answer && running) {
    answer.parts = answer.parts.map((part: any) => {
      if (part.type !== "tool-call" || part.result !== undefined) return part;
      // A specialist at work asks for tools of its own, inside its one call.
      const inside = part.toolName === "consult_agent";
      const at = inside ? 0 : waiting.findIndex((a) => a.tool_name === part.toolName);
      if (at < 0 || !waiting.length) return part;
      const [ask] = waiting.splice(at, 1);
      return {
        ...part,
        approval: { id: ask!.request_id, prompt: [inside && `${part.args?.role ?? "A specialist"} wants to use ${ask!.tool_name}`, ask!.findings_summary, ask!.exact_target].filter(Boolean).join("\n\n") },
      };
    });
  }
  close(true);
  return out;
}
