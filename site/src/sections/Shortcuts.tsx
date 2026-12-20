import { useEffect, useRef, useState } from "react";
import { Section } from "../components/Section";
import { isTypingOrModified } from "../lib/keys";

type Shortcut = { keys: string[]; action: string; detail: string };

const SHORTCUTS: Shortcut[] = [
  { keys: ["j", "k"], action: "Move", detail: "Next / previous message" },
  { keys: ["e"], action: "Archive", detail: "Out of the inbox, not deleted" },
  { keys: ["s"], action: "Star", detail: "Toggle the star" },
  { keys: ["r"], action: "Reply", detail: "Reply to the open message" },
  { keys: ["c"], action: "Compose", detail: "Start a new message" },
  { keys: ["/"], action: "Search", detail: "Jump to the search field" },
  { keys: ["t"], action: "Theme", detail: "Toggle dark / light" },
];

const ALL_KEYS = new Set(SHORTCUTS.flatMap((s) => s.keys));

export function Shortcuts() {
  const [active, setActive] = useState<string | null>(null);
  const [last, setLast] = useState<{ key: string; shortcut: Shortcut } | null>(null);
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (isTypingOrModified(e)) return;
      const key = e.key.toLowerCase();
      if (!ALL_KEYS.has(key)) return;
      // Stop Firefox's quick-find from grabbing "/" while the demo is in use.
      if (key === "/") e.preventDefault();
      setActive(key);
      const shortcut = SHORTCUTS.find((s) => s.keys.includes(key));
      if (shortcut) setLast({ key, shortcut });
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setActive(null), 180);
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.clearTimeout(timer.current);
    };
  }, []);

  return (
    <Section
      id="shortcuts"
      eyebrow="Keyboard"
      title="Hands on the home row."
      lead="Every common action is a single key. Try them here: the keys light up as you type."
    >
      <div className="grid gap-10 lg:grid-cols-[1fr_320px] lg:items-start">
        <ul className="grid overflow-hidden rounded-xl border border-line sm:grid-cols-2">
          {SHORTCUTS.map((s, i) => {
            const on = active !== null && s.keys.includes(active);
            return (
              <li
                key={s.action}
                className={`flex items-center gap-4 border-line px-5 py-4 transition-colors ${
                  i > 0 ? "border-t" : ""
                } ${i === 1 ? "sm:border-t-0" : ""} ${i % 2 === 1 ? "sm:border-l" : ""} ${i === SHORTCUTS.length - 1 && i % 2 === 0 ? "sm:col-span-2" : ""} ${on ? "bg-surface" : "bg-bg"}`}
              >
                <span className="flex w-[72px] shrink-0 items-center gap-1.5">
                  {s.keys.map((k) => (
                    <kbd key={k} className="kbd" data-active={active === k}>
                      {k}
                    </kbd>
                  ))}
                </span>
                <span className="min-w-0">
                  <span className="block text-[14px] font-medium text-fg">{s.action}</span>
                  <span className="block truncate text-[13px] text-placeholder">{s.detail}</span>
                </span>
              </li>
            );
          })}
        </ul>

        <aside className="rounded-xl border border-line bg-panel p-5">
          <p className="text-[12px] text-placeholder">status bar</p>
          <p className="mt-4 min-h-[52px] text-[14px] text-muted" aria-live="polite">
            {last ? (
              <>
                <kbd className="kbd mr-2 align-middle">{last.key}</kbd>
                <span className="text-fg">{last.shortcut.action}</span>
                <span className="text-placeholder"> · {last.shortcut.detail}</span>
              </>
            ) : (
              <>Press a key above to try it.</>
            )}
          </p>
          <div className="mt-5 border-t border-line pt-4 text-[11.5px] leading-relaxed text-placeholder">
            j/k move · s star · e archive · r reply · c compose · / search · t theme
            <br />
            Ctrl+, settings · Ctrl+Shift+X extensions · Ctrl+N compose
          </div>
        </aside>
      </div>
    </Section>
  );
}
