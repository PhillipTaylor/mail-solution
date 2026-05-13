import { useEffect, useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../api/client";
import MessageView from "../components/MessageView";

export default function Message() {
  const { id = "" } = useParams();
  const qc = useQueryClient();
  const nav = useNavigate();
  const [target, setTarget] = useState(".Archive");

  const m = useQuery({
    queryKey: ["message", id],
    queryFn: () => api.getMessage(id),
    enabled: id.length > 0,
  });

  // Mark as read once when opened.
  useEffect(() => {
    if (m.data && !m.data.flags.includes("S")) {
      api.markRead(id, true).then(() => {
        qc.invalidateQueries({ queryKey: ["folders"] });
        qc.invalidateQueries({ queryKey: ["messages"] });
      }).catch(() => { /* ignore */ });
    }
  }, [m.data, id, qc]);

  if (m.isLoading) return <div>Loading…</div>;
  if (m.error || !m.data) return <div>Error: {String(m.error)}</div>;

  async function move() {
    await api.moveMessage(id, target);
    qc.invalidateQueries({ queryKey: ["folders"] });
    qc.invalidateQueries({ queryKey: ["messages"] });
    nav(-1);
  }
  async function del() {
    await api.deleteMessage(id);
    qc.invalidateQueries({ queryKey: ["folders"] });
    qc.invalidateQueries({ queryKey: ["messages"] });
    nav(-1);
  }

  return (
    <div>
      <div className="toolbar">
        <button onClick={() => nav(-1)}>← Back</button>
        <select value={target} onChange={(e) => setTarget(e.target.value)}>
          <option value="INBOX">INBOX</option>
          <option value=".Archive">.Archive</option>
          <option value=".Quarantine.Spam">.Quarantine.Spam</option>
          <option value=".Quarantine.Virus">.Quarantine.Virus</option>
        </select>
        <button onClick={move}>Move</button>
        <button onClick={del} style={{ color: "#b91c1c" }}>Delete</button>
      </div>
      <MessageView m={m.data} />
    </div>
  );
}
