import { Link } from "react-router-dom";
import type { MessageSummary } from "../api/client";

export default function MessageList({ items, folder: _folder }: { items: MessageSummary[]; folder: string }) {
  if (items.length === 0) return <div style={{ color: "#6b7280" }}>No messages.</div>;
  return (
    <div>
      {items.map((m) => {
        const unread = !m.flags.includes("S");
        return (
          <Link key={m.id} to={`/message/${encodeURIComponent(m.id)}`} style={{ color: "inherit" }}>
            <div className={`message-row ${unread ? "unread" : ""}`}>
              <div className="from">{m.from}</div>
              <div>
                <div className="subj">
                  {m.subject || "(no subject)"}
                  {m.is_spam && <span className="badge spam">spam</span>}
                  {m.importance >= 80 && <span className="badge">important</span>}
                </div>
                {m.summary && <div className="summary">{m.summary}</div>}
              </div>
              <div style={{ color: "#6b7280", fontSize: 12, textAlign: "right" }}>
                {fmtDate(m.date)}
              </div>
            </div>
          </Link>
        );
      })}
    </div>
  );
}

function fmtDate(s: string): string {
  const d = new Date(s);
  if (Number.isNaN(d.getTime())) return "";
  const today = new Date();
  if (d.toDateString() === today.toDateString()) {
    return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  }
  return d.toLocaleDateString();
}
