import { Blocks, Download, EyeOff, Eye, Minus, Plus, RefreshCw, WifiOff, type LucideIcon } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { Section } from "../components/Section";
import { REPO_URL } from "../config";

type Point = { icon: LucideIcon; title: string; body: string };

const POINTS: Point[] = [
  {
    icon: Blocks,
    title: "Free, one click",
    body: "Open the marketplace with Ctrl+Shift+X and turn an extension on or off. There are no accounts and no paid tiers.",
  },
  {
    icon: RefreshCw,
    title: "Live catalog",
    body: "The catalog is read from GitHub each time you open it, so new extensions show up without a reinstall.",
  },
  {
    icon: WifiOff,
    title: "Native, works offline",
    body: "Extensions are Rust code that ships inside Freyr. Installing one is instant and never runs anything downloaded.",
  },
  {
    icon: Download,
    title: "Arrives with updates",
    body: "An extension that needs a newer Freyr shows “Update to get it” and comes with the signed in-app update.",
  },
];

const ROWS = [
  { from: "Maya Chen", subject: "Offer letter: final numbers", time: "9:41" },
  { from: "Bank of Example", subject: "Your statement is ready", time: "8:12" },
  { from: "Dr. Patel's office", subject: "Lab results available", time: "Yesterday" },
  { from: "Jordan Wu", subject: "Re: surprise party plan 🤫", time: "Yesterday" },
];

const MIN = 250;
const MAX = 10_000;
const STEP = 250;

function formatHold(ms: number) {
  return `${(ms / 1000).toFixed(2).replace(/\.?0+$/, "")} s`;
}

/** The Privacy Blur extension, live: press and hold to reveal. */
function PrivacyDemo() {
  const [hold, setHold] = useState(1250);
  const [progress, setProgress] = useState(0);
  const [revealed, setRevealed] = useState(false);
  const frame = useRef<number | undefined>(undefined);
  const start = useRef(0);

  const cancel = useCallback(() => {
    if (frame.current !== undefined) cancelAnimationFrame(frame.current);
    frame.current = undefined;
    setProgress(0);
  }, []);

  const begin = useCallback(() => {
    if (revealed || frame.current !== undefined) return;
    start.current = performance.now();
    const tick = (now: number) => {
      const p = Math.min(1, (now - start.current) / hold);
      if (p >= 1) {
        frame.current = undefined;
        setProgress(0);
        setRevealed(true);
        return;
      }
      setProgress(p);
      frame.current = requestAnimationFrame(tick);
    };
    frame.current = requestAnimationFrame(tick);
  }, [hold, revealed]);

  useEffect(() => cancel, [cancel]);

  // Like the app re-covering on focus loss: leaving the card hides it again.
  const conceal = () => {
    cancel();
    setRevealed(false);
  };

  const ring = 2 * Math.PI * 26;

  return (
    <div
      className="overflow-hidden rounded-xl border border-line bg-bg shadow-[0_24px_60px_-30px_rgba(0,0,0,0.5)]"
      onMouseLeave={conceal}
    >
      <div className="flex items-center justify-between border-b border-line px-4 py-2.5">
        <span className="inline-flex items-center gap-2 text-[12px] text-placeholder">
          <EyeOff size={13} className="text-accent" aria-hidden="true" />
          Privacy Blur · try it
        </span>
        <div className="flex items-center gap-1 rounded-md border border-line-strong p-0.5" aria-label="Hold time">
          <button
            type="button"
            aria-label="Shorter hold"
            disabled={hold <= MIN}
            onClick={() => setHold((h) => Math.max(MIN, h - STEP))}
            className="grid size-6 place-items-center rounded text-muted transition-colors hover:bg-surface hover:text-fg disabled:opacity-35"
          >
            <Minus size={13} aria-hidden="true" />
          </button>
          <span className="w-14 text-center text-[12px] font-semibold tabular-nums text-fg" aria-live="polite">
            {formatHold(hold)}
          </span>
          <button
            type="button"
            aria-label="Longer hold"
            disabled={hold >= MAX}
            onClick={() => setHold((h) => Math.min(MAX, h + STEP))}
            className="grid size-6 place-items-center rounded text-muted transition-colors hover:bg-surface hover:text-fg disabled:opacity-35"
          >
            <Plus size={13} aria-hidden="true" />
          </button>
        </div>
      </div>

      <div className="relative">
        <ul
          className={`divide-y divide-line transition-[filter] duration-300 ${revealed ? "" : "blur-[7px] select-none"}`}
          aria-hidden={!revealed}
        >
          {ROWS.map((r) => (
            <li key={r.subject} className="flex items-center gap-3 px-4 py-3.5">
              <span className="grid size-8 shrink-0 place-items-center rounded-full bg-surface text-[11px] font-semibold text-muted">
                {r.from
                  .split(" ")
                  .map((w) => w[0])
                  .join("")
                  .slice(0, 2)}
              </span>
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[13.5px] font-medium text-fg">{r.from}</span>
                <span className="block truncate text-[13px] text-muted">{r.subject}</span>
              </span>
              <span className="text-[11.5px] text-placeholder">{r.time}</span>
            </li>
          ))}
        </ul>

        {revealed ? (
          <button
            type="button"
            onClick={conceal}
            className="absolute right-3 top-3 inline-flex items-center gap-1.5 rounded-md border border-line-strong bg-panel/90 px-2.5 py-1 text-[12px] text-fg backdrop-blur transition-colors hover:bg-surface"
          >
            <EyeOff size={13} aria-hidden="true" />
            Hide again
          </button>
        ) : (
          <div className="absolute inset-0 grid place-items-center">
            <button
              type="button"
              onPointerDown={(e) => {
                e.currentTarget.setPointerCapture(e.pointerId);
                begin();
              }}
              onPointerUp={cancel}
              onPointerCancel={cancel}
              onKeyDown={(e) => {
                if ((e.key === " " || e.key === "Enter") && !e.repeat) {
                  e.preventDefault();
                  begin();
                }
              }}
              onKeyUp={(e) => {
                if (e.key === " " || e.key === "Enter") cancel();
              }}
              onContextMenu={(e) => e.preventDefault()}
              className="flex touch-none select-none flex-col items-center gap-3 rounded-xl border border-line bg-panel/95 px-8 py-6 shadow-lg backdrop-blur"
            >
              <span className="relative grid size-[60px] place-items-center">
                <svg viewBox="0 0 60 60" className="absolute inset-0 -rotate-90" aria-hidden="true">
                  <circle cx="30" cy="30" r="26" fill="none" strokeWidth="3" className="stroke-line-strong" />
                  <circle
                    cx="30"
                    cy="30"
                    r="26"
                    fill="none"
                    strokeWidth="3"
                    strokeLinecap="round"
                    className="stroke-accent"
                    strokeDasharray={ring}
                    strokeDashoffset={ring * (1 - progress)}
                  />
                </svg>
                {progress > 0 ? (
                  <Eye size={22} className="text-accent" aria-hidden="true" />
                ) : (
                  <EyeOff size={22} className="text-muted" aria-hidden="true" />
                )}
              </span>
              <span className="text-[14px] font-semibold text-fg">Content hidden</span>
              <span className="text-[12px] text-muted">Press and hold for {formatHold(hold)} to reveal</span>
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

export function Extensions() {
  return (
    <Section
      id="extensions"
      eyebrow="Extensions"
      title="Make it yours, for free."
      lead="Freyr has a built-in marketplace of free extensions. The first one is Privacy Blur, which keeps your inbox covered until you press and hold to reveal it."
    >
      <div className="grid gap-12 lg:grid-cols-[1fr_1.1fr] lg:gap-16">
        <div>
          <ul className="grid gap-x-10 gap-y-8 sm:grid-cols-2">
            {POINTS.map(({ icon: Icon, title, body }) => (
              <li key={title}>
                <Icon size={18} strokeWidth={1.75} className="text-accent" aria-hidden="true" />
                <h3 className="mt-3 text-[15px] font-semibold text-fg">{title}</h3>
                <p className="mt-1.5 text-[14px] leading-relaxed text-muted">{body}</p>
              </li>
            ))}
          </ul>
          <div className="mt-10 rounded-xl border border-line bg-panel p-5">
            <div className="flex items-center gap-3">
              <span className="grid size-10 place-items-center rounded-lg bg-accent text-accent-fg">
                <EyeOff size={19} aria-hidden="true" />
              </span>
              <div className="min-w-0 flex-1">
                <p className="flex items-center gap-2 text-[14px] font-semibold text-fg">
                  Privacy Blur
                  <span className="rounded-full bg-surface px-2 py-px text-[11px] font-semibold text-success">Free</span>
                </p>
                <p className="text-[13px] text-muted">
                  Press and hold to reveal, with a hold time you choose. It covers itself again when Freyr loses focus,
                  and keeps subjects out of the title bar and notifications.
                </p>
              </div>
            </div>
          </div>
          <a
            href={`${REPO_URL}/tree/main/extensions`}
            target="_blank"
            rel="noreferrer"
            className="mt-4 inline-block text-[13px] text-accent hover:underline"
          >
            Browse the catalog on GitHub →
          </a>
        </div>

        <PrivacyDemo />
      </div>
    </Section>
  );
}
