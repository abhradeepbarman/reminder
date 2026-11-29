import { useState, type FormEvent } from "react";
import { api, errorMessage } from "../lib/api";
import type { Item, ItemInput, Priority } from "../lib/types";
import { Modal } from "./Modal";
import { ReminderPicker, toRequest, type ReminderChoice } from "./ReminderPicker";

const PRIORITIES: Priority[] = ["low", "medium", "high", "urgent"];

interface Props {
  item?: Item;
  onClose: () => void;
  onSaved: (item: Item) => void;
}

export function ItemForm({ item, onClose, onSaved }: Props) {
  const editing = !!item;
  const [form, setForm] = useState<ItemInput>({
    title: item?.title ?? "",
    description: item?.description ?? "",
    url: item?.url ?? "",
    notes: item?.notes ?? "",
    priority: item?.priority ?? "medium",
  });
  const [reminder, setReminder] = useState<ReminderChoice>({ kind: "days", days: 1 });
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const set = <K extends keyof ItemInput>(key: K, value: ItemInput[K]) => setForm((f) => ({ ...f, [key]: value }));

  async function submit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    const remind = toRequest(reminder);
    if (!editing && !remind) {
      setError("Pick today or a later date for the reminder.");
      return;
    }
    setSaving(true);
    try {
      const saved = editing ? await api.updateItem(item.id, form) : await api.createItem(form, remind!);
      onSaved(saved);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setSaving(false);
    }
  }

  return (
    <Modal
      title={editing ? "Edit item" : "New item"}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="btn btn-ghost" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" form="item-form" className="btn btn-primary" disabled={saving}>
            {saving ? "Saving…" : editing ? "Save changes" : "Create"}
          </button>
        </>
      }
    >
      <form id="item-form" className="form" onSubmit={submit}>
        <label className="field">
          <span>Title</span>
          <input
            className="input"
            value={form.title}
            onChange={(e) => set("title", e.target.value)}
            placeholder="What do you want to revisit?"
            maxLength={200}
            required
            autoFocus
          />
        </label>

        <label className="field">
          <span>Description</span>
          <textarea
            className="input"
            rows={3}
            value={form.description}
            onChange={(e) => set("description", e.target.value)}
            placeholder="Context, problem statement, why it matters…"
          />
        </label>

        <label className="field">
          <span>Reference URL</span>
          <input
            className="input"
            type="url"
            value={form.url}
            onChange={(e) => set("url", e.target.value)}
            placeholder="https://…"
          />
        </label>

        <label className="field">
          <span>Notes</span>
          <textarea
            className="input"
            rows={3}
            value={form.notes}
            onChange={(e) => set("notes", e.target.value)}
            placeholder="Anything you want to see when the reminder arrives"
          />
        </label>

        <div className="field">
          <span>Priority</span>
          <div className="segmented" role="radiogroup" aria-label="Priority">
            {PRIORITIES.map((p) => (
              <button
                key={p}
                type="button"
                role="radio"
                aria-checked={form.priority === p}
                className={`segment priority-${p} ${form.priority === p ? "segment-active" : ""}`}
                onClick={() => set("priority", p)}
              >
                {p}
              </button>
            ))}
          </div>
        </div>

        {!editing && (
          <div className="field">
            <span>Remind me</span>
            <ReminderPicker value={reminder} onChange={setReminder} allowNone />
          </div>
        )}

        {error && <p className="form-error">{error}</p>}
      </form>
    </Modal>
  );
}
