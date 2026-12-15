/** Calls to the Rust agent this page is served from. */
export async function api<T = any>(path: string, method = "GET", body?: unknown): Promise<T> {
  const reply = await fetch(`/api${path}`, {
    method,
    ...(body === undefined
      ? {}
      : { headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) }),
  });
  const text = await reply.text();
  let data: any;
  try {
    data = JSON.parse(text);
  } catch {
    data = undefined;
  }
  if (!reply.ok) throw new Error(data?.detail ?? (text || `The agent answered ${reply.status}`));
  return data as T;
}

export type ModelSlot = { provider_id: string; model: string };

export type Chat = {
  id: string;
  session_id: string;
  name: string;
  status: "running" | "idle";
  archived: boolean;
  pinned: boolean;
  updated_at: string;
  model: ModelSlot | null;
};

/** A saved or streamed entry of a chat, as the agent keeps it. */
export type Item = {
  id: string;
  type: string;
  role: string;
  status?: string;
  content: any[];
  metadata?: any;
};

export type Approval = {
  request_id: string;
  session_id: string;
  tool_name: string;
  exact_target: string;
  findings_summary: string;
};
