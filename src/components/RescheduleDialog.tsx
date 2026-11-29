import { useState } from "react";
import { api, errorMessage } from "../lib/api";
import type { Item } from "../lib/types";
import { Modal } from "./Modal";
import { ReminderPicker, toRequest, type ReminderChoice } from "./ReminderPicker";

interface Props {
  item: Item;
  onClose: () => void;
  onSaved: (item: Item) => void;
}

export function RescheduleDialog({ item, onClose, onSaved }: Props) {
  const [choice, setChoice] = useState<ReminderChoice>({ kind: "days", days: 1 });
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  async function save() {
    const remind = toRequest(choice);
    if (!remind) {
      setError("Pick today or a later date.");
      return;
    }
    setSaving(true);
    try {
      onSaved(await api.schedule(item.id, remind));
    } catch (e) {
      setError(errorMessage(e));
      setSaving(false);
    }
  }

  return (
    <Modal
      title="Remind me again"
      onClose={onClose}
      footer={
        <>
          <button className="btn btn-ghost" onClick={onClose}>
            Cancel
          </button>
          <button className="btn btn-primary" onClick={save} disabled={saving}>
            {saving ? "Saving…" : choice.kind === "now" ? "Send now" : "Schedule reminder"}
          </button>
        </>
      }
    >
      <p className="muted reschedule-title">{item.title}</p>
      <ReminderPicker value={choice} onChange={setChoice} />
      {error && <p className="form-error">{error}</p>}
    </Modal>
  );
}
