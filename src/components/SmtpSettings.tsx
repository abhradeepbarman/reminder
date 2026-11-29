import { useEffect, useState, type FormEvent } from "react";
import { api, errorMessage } from "../lib/api";
import type { SmtpConfig, SmtpSecurity } from "../lib/types";
import { useConfirm } from "./Confirm";
import { Modal } from "./Modal";
import { useToast } from "./Toasts";

const PROVIDERS: { label: string; host: string; port: number; security: SmtpSecurity }[] = [
  { label: "Gmail", host: "smtp.gmail.com", port: 587, security: "starttls" },
  { label: "Outlook", host: "smtp.office365.com", port: 587, security: "starttls" },
  { label: "Yahoo", host: "smtp.mail.yahoo.com", port: 465, security: "tls" },
  { label: "iCloud", host: "smtp.mail.me.com", port: 587, security: "starttls" },
];

const DEFAULT_PORT: Record<SmtpSecurity, number> = { starttls: 587, tls: 465, none: 25 };

export function SmtpSettings({ onClose }: { onClose: () => void }) {
  const toast = useToast();
  const confirm = useConfirm();
  const [cfg, setCfg] = useState<SmtpConfig>({
    host: "",
    port: 587,
    security: "starttls",
    username: "",
    fromAddress: "",
    fromName: "Reminder",
    recipient: "",
    enabled: true,
  });
  const [password, setPassword] = useState("");
  const [hasPassword, setHasPassword] = useState(false);
  const [exists, setExists] = useState(false);
  const [busy, setBusy] = useState<null | "save" | "test" | "delete">(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api
      .smtpGet()
      .then((v) => {
        if (!v) return;
        const { hasPassword, updatedAt: _u, ...config } = v;
        setCfg(config);
        setHasPassword(hasPassword);
        setExists(true);
      })
      .catch((e) => setError(errorMessage(e)));
  }, []);

  const set = <K extends keyof SmtpConfig>(k: K, v: SmtpConfig[K]) => setCfg((c) => ({ ...c, [k]: v }));
  const input = () => ({ ...cfg, password: password ? password : undefined });

  async function save(e: FormEvent) {
    e.preventDefault();
    setError(null);
    setBusy("save");
    try {
      const saved = await api.smtpSave(input());
      setHasPassword(saved.hasPassword);
      setExists(true);
      setPassword("");
      toast("Email settings saved", "success");
      onClose();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  async function test() {
    setError(null);
    setBusy("test");
    try {
      await api.smtpTest(input());
      toast(`Test email sent to ${cfg.recipient}`, "success");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  async function remove() {
    if (!(await confirm("Remove email settings", "Remove your SMTP settings and stored password?", "Remove")))
      return;
    setBusy("delete");
    try {
      await api.smtpDelete();
      toast("Email settings removed", "info");
      onClose();
    } catch (err) {
      setError(errorMessage(err));
      setBusy(null);
    }
  }

  return (
    <Modal
      title="Email notifications"
      onClose={onClose}
      wide
      footer={
        <>
          {exists && (
            <button type="button" className="btn btn-ghost btn-danger footer-left" onClick={remove} disabled={!!busy}>
              Remove
            </button>
          )}
          <button type="button" className="btn btn-secondary" onClick={test} disabled={!!busy}>
            {busy === "test" ? "Sending…" : "Send test email"}
          </button>
          <button type="submit" form="smtp-form" className="btn btn-primary" disabled={!!busy}>
            {busy === "save" ? "Saving…" : "Save"}
          </button>
        </>
      }
    >
      <form id="smtp-form" className="form" onSubmit={save}>
        <p className="muted">
          Reminders are emailed through your own SMTP account. Your password is kept in the system keychain, never in
          the app database.
        </p>

        <div className="chips">
          {PROVIDERS.map((p) => (
            <button
              key={p.label}
              type="button"
              className={`chip ${cfg.host === p.host ? "chip-active" : ""}`}
              onClick={() => setCfg((c) => ({ ...c, host: p.host, port: p.port, security: p.security }))}
            >
              {p.label}
            </button>
          ))}
        </div>

        <div className="grid-3">
          <label className="field span-2">
            <span>SMTP host</span>
            <input className="input" value={cfg.host} onChange={(e) => set("host", e.target.value)} required />
          </label>
          <label className="field">
            <span>Port</span>
            <input
              className="input"
              type="number"
              min={1}
              max={65535}
              value={cfg.port}
              onChange={(e) => set("port", Number(e.target.value))}
              required
            />
          </label>
        </div>

        <label className="field">
          <span>Security</span>
          <select
            className="input"
            value={cfg.security}
            onChange={(e) => {
              const security = e.target.value as SmtpSecurity;
              setCfg((c) => ({ ...c, security, port: DEFAULT_PORT[security] }));
            }}
          >
            <option value="starttls">STARTTLS (port 587)</option>
            <option value="tls">TLS / SSL (port 465)</option>
            <option value="none">None (unencrypted, not recommended)</option>
          </select>
        </label>

        <div className="grid-2">
          <label className="field">
            <span>Username</span>
            <input
              className="input"
              value={cfg.username}
              onChange={(e) => set("username", e.target.value)}
              autoComplete="username"
            />
          </label>
          <label className="field">
            <span>Password {hasPassword && <em className="muted">(stored)</em>}</span>
            <input
              className="input"
              type="password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              placeholder={hasPassword ? "Leave blank to keep current" : "App password"}
              autoComplete="current-password"
            />
          </label>
        </div>

        <div className="grid-2">
          <label className="field">
            <span>From address</span>
            <input
              className="input"
              type="email"
              value={cfg.fromAddress}
              onChange={(e) => set("fromAddress", e.target.value)}
              required
            />
          </label>
          <label className="field">
            <span>From name</span>
            <input className="input" value={cfg.fromName} onChange={(e) => set("fromName", e.target.value)} />
          </label>
        </div>

        <label className="field">
          <span>Send reminders to</span>
          <input
            className="input"
            type="email"
            value={cfg.recipient}
            onChange={(e) => set("recipient", e.target.value)}
            required
          />
        </label>

        <label className="toggle">
          <input type="checkbox" checked={cfg.enabled} onChange={(e) => set("enabled", e.target.checked)} />
          <span>Send reminder emails</span>
        </label>

        {cfg.host.includes("gmail") && (
          <p className="hint">Gmail needs an App Password (Google Account → Security → App passwords).</p>
        )}
        {error && <p className="form-error">{error}</p>}
      </form>
    </Modal>
  );
}
