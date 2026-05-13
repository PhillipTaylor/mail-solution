import { useState } from "react";
import type { MessageDetail } from "../api/client";

export default function MessageView({ m }: { m: MessageDetail }) {
  const [showHtml, setShowHtml] = useState(false);
  const hasHtml = m.body_html.length > 0;

  return (
    <article>
      <h2 style={{ marginBottom: 4 }}>{m.subject || "(no subject)"}</h2>
      <table className="headers-table">
        <tbody>
          <tr><td>From</td><td>{m.from}</td></tr>
          <tr><td>To</td><td>{m.to.join(", ")}</td></tr>
          {m.cc.length > 0 && <tr><td>Cc</td><td>{m.cc.join(", ")}</td></tr>}
          <tr><td>Date</td><td>{m.date}</td></tr>
        </tbody>
      </table>
      {m.summary && (
        <div style={{ background: "#eef2ff", padding: 10, borderRadius: 6, marginBottom: 12 }}>
          <strong>Summary:</strong> {m.summary} <em style={{ color: "#6b7280" }}>(importance {m.importance})</em>
        </div>
      )}
      {hasHtml && (
        <div className="toolbar">
          <button onClick={() => setShowHtml(!showHtml)}>
            {showHtml ? "Show plain text" : "Show HTML"}
          </button>
        </div>
      )}
      {showHtml ? (
        <iframe
          title="message-html"
          sandbox=""
          srcDoc={m.body_html}
          style={{ width: "100%", height: "70vh", border: "1px solid #e5e7eb", borderRadius: 6 }}
        />
      ) : (
        <pre className="body">{m.body_text || "(no text body)"}</pre>
      )}
      {m.parts.some((p) => p.filename) && (
        <div style={{ marginTop: 12 }}>
          <h3>Attachments</h3>
          <ul>
            {m.parts.filter((p) => p.filename).map((p) => (
              <li key={p.idx}>
                <a href={`/api/messages/${encodeURIComponent(m.id)}/part/${p.idx}`} download={p.filename}>
                  {p.filename}
                </a>{" "}
                <span style={{ color: "#6b7280" }}>({p.content_type}, {p.size_bytes} bytes)</span>
              </li>
            ))}
          </ul>
        </div>
      )}
    </article>
  );
}
