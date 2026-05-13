import { useParams } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { api } from "../api/client";
import MessageList from "../components/MessageList";

export default function Mailbox() {
  const { folder = "INBOX" } = useParams();
  const q = useQuery({
    queryKey: ["messages", folder],
    queryFn: () => api.listMessages(folder),
  });

  return (
    <div>
      <h1 style={{ marginTop: 0 }}>{folder === "INBOX" ? "Inbox" : folder}</h1>
      {q.isLoading && <div>Loading…</div>}
      {q.error && <div>Error: {String(q.error)}</div>}
      {q.data && <MessageList items={q.data.items} folder={folder} />}
    </div>
  );
}
