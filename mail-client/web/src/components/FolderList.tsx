import { useQuery } from "@tanstack/react-query";
import { Link, useParams } from "react-router-dom";
import { api } from "../api/client";

export default function FolderList() {
  const { folder } = useParams();
  const q = useQuery({ queryKey: ["folders"], queryFn: api.folders });

  if (q.isLoading) return <div>Loading folders…</div>;
  if (q.error) return <div>Error: {String(q.error)}</div>;
  return (
    <div>
      <h2>Folders</h2>
      <ul>
        {(q.data ?? []).map((f) => (
          <li key={f.name}>
            <Link
              to={`/mailbox/${encodeURIComponent(f.name)}`}
              className={f.name === folder ? "active" : undefined}
            >
              <span>{prettyName(f.name)}</span>
              <span className="unread">{f.unread > 0 ? f.unread : ""}</span>
            </Link>
          </li>
        ))}
      </ul>
    </div>
  );
}

function prettyName(name: string) {
  if (name === "INBOX") return "Inbox";
  return name.replace(/^\./, "").replace(/\./g, " / ");
}
