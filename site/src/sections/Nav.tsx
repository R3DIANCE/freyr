import { Moon, Sun, Zap, ZapOff } from "lucide-react";
import { Logo } from "../components/Logo";
import { GitHubMark } from "../components/GitHubMark";
import { REPO_URL } from "../config";
import { toggleTheme, useTheme } from "../lib/theme";
import { toggleMotion, useReducedMotion, useSystemReducedMotion } from "../lib/useReducedMotion";

const LINKS = [
  { href: "#features", label: "Features" },
  { href: "#extensions", label: "Extensions" },
  { href: "#privacy", label: "Privacy" },
  { href: "#shortcuts", label: "Shortcuts" },
  { href: "#build", label: "Build" },
];

/** `home` is the relative path to the landing page: "" on it, "../" on a subpage. */
export function Nav({ home = "" }: { home?: string }) {
  const theme = useTheme();
  const next = theme === "dark" ? "light" : "dark";
  const still = useReducedMotion();
  const systemStill = useSystemReducedMotion();
  const motionLabel = still
    ? "Turn animations on"
    : `Turn animations off${systemStill ? " (your system prefers reduced motion)" : ""}`;

  return (
    <header className="sticky top-0 z-40 border-b border-line bg-bg/80 backdrop-blur-md supports-[backdrop-filter]:bg-bg/70">
      <nav aria-label="Primary" className="mx-auto flex h-14 max-w-6xl items-center justify-between px-5 sm:px-8">
        <a href={home || "#top"} aria-label="Freyr home" className="rounded-md">
          <Logo />
        </a>

        <ul className="hidden items-center gap-7 md:flex">
          {LINKS.map((l) => (
            <li key={l.href}>
              <a href={home + l.href} className="text-[13px] text-muted transition-colors hover:text-fg">
                {l.label}
              </a>
            </li>
          ))}
        </ul>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={toggleMotion}
            aria-label={motionLabel}
            aria-pressed={!still}
            title={motionLabel}
            className="grid size-8 place-items-center rounded-md border border-line text-muted transition-colors hover:border-line-strong hover:text-fg"
          >
            {still ? <ZapOff size={15} aria-hidden="true" /> : <Zap size={15} aria-hidden="true" />}
          </button>
          <button
            type="button"
            onClick={toggleTheme}
            aria-label={`Switch to ${next} theme (shortcut: t)`}
            title={`Switch to ${next} theme (t)`}
            className="grid size-8 place-items-center rounded-md border border-line text-muted transition-colors hover:border-line-strong hover:text-fg"
          >
            {theme === "dark" ? <Sun size={15} aria-hidden="true" /> : <Moon size={15} aria-hidden="true" />}
          </button>
          <a
            href={REPO_URL}
            target="_blank"
            rel="noreferrer"
            className="inline-flex h-8 items-center gap-2 rounded-md border border-line px-3 text-[13px] text-fg transition-colors hover:border-line-strong hover:bg-panel"
          >
            <GitHubMark className="size-[15px]" />
            <span>GitHub</span>
          </a>
        </div>
      </nav>
    </header>
  );
}
