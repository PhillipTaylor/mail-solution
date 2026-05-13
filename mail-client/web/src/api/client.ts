// Thin fetch wrapper around the mail-client backend. All endpoints share the
// session cookie minted by `/api/auth/login`, so we always send credentials.

export type Folder = { name: string; unread: number; total: number };
export type MessageSummary = {
  id: string;
  from: string;
  subject: string;
  date: string;
  flags: string;
  size_bytes: number;
  summary: string;
  importance: number;
  is_spam: boolean;
};
export type PartInfo = { idx: number; content_type: string; filename?: string; size_bytes: number };
export type MessageDetail = MessageSummary & {
  to: string[];
  cc: string[];
  headers: Record<string, string>;
  parts: PartInfo[];
  body_text: string;
  body_html: string;
};
export type ListResp = { items: MessageSummary[]; next_cursor: string | null };

async function req(path: string, init: RequestInit = {}): Promise<Response> {
  const res = await fetch(path, { credentials: "same-origin", ...init });
  if (res.status === 401) throw new UnauthorizedError();
  if (!res.ok) throw new Error(`${res.status} ${res.statusText}: ${await res.text()}`);
  return res;
}

export class UnauthorizedError extends Error {
  constructor() { super("unauthorized"); this.name = "UnauthorizedError"; }
}

export const api = {
  async login(username: string, password: string): Promise<void> {
    const res = await fetch("/api/auth/login", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ username, password }),
    });
    if (res.status === 401) throw new Error("Invalid username or password.");
    if (!res.ok) throw new Error(`Login failed: ${res.status}`);
  },
  async logout(): Promise<void> { await req("/api/auth/logout", { method: "POST" }); },
  async me(): Promise<{ username: string }> {
    const r = await req("/api/auth/me");
    return r.json();
  },
  async folders(): Promise<Folder[]> {
    const r = await req("/api/folders");
    return r.json();
  },
  async listMessages(folder: string, cursor?: string, limit = 50): Promise<ListResp> {
    const url = new URL(`/api/folders/${encodeURIComponent(folder)}/messages`, window.location.origin);
    url.searchParams.set("limit", String(limit));
    if (cursor) url.searchParams.set("cursor", cursor);
    const r = await req(url.pathname + url.search);
    return r.json();
  },
  async getMessage(id: string): Promise<MessageDetail> {
    const r = await req(`/api/messages/${encodeURIComponent(id)}`);
    return r.json();
  },
  async moveMessage(id: string, to_folder: string): Promise<void> {
    await req(`/api/messages/${encodeURIComponent(id)}/move`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ to_folder }),
    });
  },
  async markRead(id: string, read: boolean): Promise<void> {
    await req(`/api/messages/${encodeURIComponent(id)}/mark-read`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ read }),
    });
  },
  async deleteMessage(id: string): Promise<void> {
    await req(`/api/messages/${encodeURIComponent(id)}`, { method: "DELETE" });
  },
  async getRules(): Promise<string> {
    const r = await req("/api/rules");
    return r.text();
  },
  async putRules(yaml: string): Promise<void> {
    await req("/api/rules", {
      method: "PUT",
      headers: { "Content-Type": "text/yaml" },
      body: yaml,
    });
  },
};
