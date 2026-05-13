import { Navigate, Route, Routes, useNavigate } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { useEffect } from "react";
import { api, UnauthorizedError } from "./api/client";
import Login from "./pages/Login";
import Mailbox from "./pages/Mailbox";
import Message from "./pages/Message";
import Rules from "./pages/Rules";
import FolderList from "./components/FolderList";

export default function App() {
  const me = useQuery({ queryKey: ["me"], queryFn: api.me });
  const nav = useNavigate();

  useEffect(() => {
    if (me.error instanceof UnauthorizedError) nav("/login", { replace: true });
  }, [me.error, nav]);

  if (me.isLoading) return <div className="login">Loading…</div>;
  if (!me.data) {
    return (
      <Routes>
        <Route path="/login" element={<Login onLoggedIn={() => me.refetch()} />} />
        <Route path="*" element={<Navigate to="/login" replace />} />
      </Routes>
    );
  }

  return (
    <div className="layout">
      <aside className="sidebar">
        <div style={{ marginBottom: 16, fontWeight: 600 }}>{me.data.username}</div>
        <FolderList />
        <div style={{ marginTop: 24 }}>
          <a href="/rules">Rules</a>
          <button
            style={{ marginTop: 12, background: "none", border: "none", color: "#6b7280", padding: 0 }}
            onClick={async () => { await api.logout(); me.refetch(); nav("/login"); }}
          >
            Sign out
          </button>
        </div>
      </aside>
      <main className="main">
        <Routes>
          <Route path="/" element={<Navigate to="/mailbox/INBOX" replace />} />
          <Route path="/mailbox/:folder" element={<Mailbox />} />
          <Route path="/message/:id" element={<Message />} />
          <Route path="/rules" element={<Rules />} />
          <Route path="*" element={<div>Not found</div>} />
        </Routes>
      </main>
    </div>
  );
}
