import { useEffect, useState } from "react";
import { api } from "../api/client";

export default function Rules() {
  const [yaml, setYaml] = useState("");
  const [original, setOriginal] = useState("");
  const [status, setStatus] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api.getRules().then((y) => { setYaml(y); setOriginal(y); }).catch((e) => setStatus(String(e)));
  }, []);

  async function save() {
    setBusy(true);
    setStatus(null);
    try {
      await api.putRules(yaml);
      setOriginal(yaml);
      setStatus("Saved.");
    } catch (e) {
      setStatus(`Save failed: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setBusy(false);
    }
  }

  const dirty = yaml !== original;

  return (
    <div>
      <h1 style={{ marginTop: 0 }}>Rules</h1>
      <p style={{ color: "#6b7280" }}>
        Edit your <code>.rules.yml</code> file. Saving validates YAML syntax.
      </p>
      <div className="toolbar">
        <button onClick={save} disabled={!dirty || busy}>
          {busy ? "Saving…" : "Save"}
        </button>
        <button onClick={() => setYaml(original)} disabled={!dirty || busy}>Revert</button>
        {status && <span style={{ color: status.startsWith("Save failed") ? "#b91c1c" : "#15803d" }}>{status}</span>}
      </div>
      <textarea
        className="rules-editor"
        value={yaml}
        onChange={(e) => setYaml(e.target.value)}
        spellCheck={false}
      />
    </div>
  );
}
