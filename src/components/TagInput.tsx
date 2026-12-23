import { useId, useState, type KeyboardEvent } from "react";
import { CloseIcon, PlusIcon } from "./icons";

interface Props {
  id?: string;
  value: string[];
  onChange: (tags: string[]) => void;
  /** Genre yang sudah ada, untuk saran. */
  suggestions: string[];
  placeholder?: string;
}

/** Ketik genre lalu Enter atau koma. Backspace di kotak kosong menghapus chip terakhir. */
export function TagInput({ id, value, onChange, suggestions, placeholder }: Props) {
  const [text, setText] = useState("");
  const [focused, setFocused] = useState(false);
  const listId = useId();
  const chosen = new Set(value.map((v) => v.toLowerCase()));

  function add(raw: string) {
    const name = raw.trim();
    if (!name) return;
    // Pakai penulisan genre yang sudah ada kalau hanya beda huruf besar/kecil.
    const existing = suggestions.find((s) => s.toLowerCase() === name.toLowerCase()) ?? name;
    if (!chosen.has(existing.toLowerCase())) onChange([...value, existing]);
    setText("");
  }

  function remove(tag: string) {
    onChange(value.filter((v) => v !== tag));
  }

  function onKeyDown(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === "Enter" || e.key === ",") {
      e.preventDefault();
      add(text);
    } else if (e.key === "Backspace" && !text && value.length > 0) {
      remove(value[value.length - 1]);
    }
  }

  const q = text.trim().toLowerCase();
  const matches = suggestions
    .filter((s) => !chosen.has(s.toLowerCase()) && (!q || s.toLowerCase().includes(q)))
    .slice(0, 8);
  const isNew = q && !suggestions.some((s) => s.toLowerCase() === q);

  return (
    <div>
      <div className="min-h-10 flex flex-wrap items-center gap-1.5 bg-sunken border border-line rounded-lg px-2 py-1.5 focus-within:ring-2 focus-within:ring-accent focus-within:border-transparent">
        {value.map((tag) => (
          <span key={tag} className="h-7 inline-flex items-center gap-1 pl-2.5 pr-1 rounded-full bg-surface border border-line text-sm text-ink">
            {tag}
            <button type="button" onClick={() => remove(tag)} aria-label={`Hapus genre ${tag}`}
              className="w-5 h-5 flex items-center justify-center rounded-full text-muted hover:text-danger hover:bg-danger-soft">
              <CloseIcon size={11} />
            </button>
          </span>
        ))}
        <input
          id={id}
          value={text}
          onChange={(e) => setText(e.target.value.replace(/[,;]/g, ""))}
          onKeyDown={onKeyDown}
          onFocus={() => setFocused(true)}
          onBlur={() => { setFocused(false); add(text); }}
          aria-describedby={listId}
          placeholder={value.length === 0 ? placeholder ?? "Ketik genre lalu Enter" : ""}
          className="flex-1 min-w-28 h-7 bg-transparent px-1 text-sm text-ink placeholder-muted focus:outline-none"
        />
      </div>
      {(focused || q) && (matches.length > 0 || isNew) && (
        <div id={listId} className="mt-1.5 flex flex-wrap gap-1.5">
          {matches.map((s) => (
            // onMouseDown supaya klik terjadi sebelum kotak kehilangan fokus.
            <button key={s} type="button" onMouseDown={(e) => { e.preventDefault(); add(s); }}
              className="h-7 px-2.5 rounded-full border border-dashed border-line-strong text-xs text-ink-soft hover:text-accent hover:border-accent">
              + {s}
            </button>
          ))}
          {isNew && (
            <button type="button" onMouseDown={(e) => { e.preventDefault(); add(text); }}
              className="h-7 inline-flex items-center gap-1 px-2.5 rounded-full border border-dashed border-accent text-xs text-accent">
              <PlusIcon size={11} /> Genre baru "{text.trim()}"
            </button>
          )}
        </div>
      )}
    </div>
  );
}

/** Chip genre untuk tampilan (tidak bisa diubah). */
export function GenreChips({ tags, size = "sm" }: { tags: string[]; size?: "xs" | "sm" }) {
  if (tags.length === 0) return null;
  const cls = size === "xs" ? "text-xs px-2 py-0.5" : "text-xs px-2.5 py-1";
  return (
    <span className="inline-flex flex-wrap gap-1.5">
      {tags.map((t) => (
        <span key={t} className={`${cls} border border-line text-ink-soft rounded-full`}>{t}</span>
      ))}
    </span>
  );
}
