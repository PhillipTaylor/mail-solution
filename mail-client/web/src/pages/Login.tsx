import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { api } from "../api/client";

export default function Login({ onLoggedIn }: { onLoggedIn: () => void }) {
  const [u, setU] = useState("");
  const [p, setP] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const nav = useNavigate();

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setErr(null);
    setBusy(true);
    try {
      await api.login(u, p);
      onLoggedIn();
      nav("/", { replace: true });
    } catch (ex: unknown) {
      setErr(ex instanceof Error ? ex.message : String(ex));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form className="login" onSubmit={submit}>
      <h1 style={{ marginTop: 0 }}>Sign in</h1>
      <input
        autoFocus
        placeholder="email@example.com"
        value={u}
        onChange={(e) => setU(e.target.value)}
        autoComplete="username"
      />
      <input
        type="password"
        placeholder="password"
        value={p}
        onChange={(e) => setP(e.target.value)}
        autoComplete="current-password"
      />
      <button type="submit" disabled={busy || !u || !p}>
        {busy ? "Signing in…" : "Sign in"}
      </button>
      {err && <div className="err">{err}</div>}
    </form>
  );
}
