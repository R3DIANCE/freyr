import { Bell, Blocks, Cpu, Download, Keyboard, Monitor, RefreshCw, SunMoon, Users, type LucideIcon } from "lucide-react";
import type { CSSProperties } from "react";
import SpotlightCard from "../components/SpotlightCard";
import { Section } from "../components/Section";
import { useTheme } from "../lib/theme";

type Feature = { icon: LucideIcon; title: string; body: string; tag?: string };

const FEATURES: Feature[] = [
  {
    icon: Cpu,
    title: "Native, GPU-rendered",
    body: "A Rust application drawn on the GPU by GPUI, the framework behind the Zed editor. No browser engine, no Electron.",
    tag: "Rust · GPUI",
  },
  {
    icon: Monitor,
    title: "Windows, macOS, Linux",
    body: "One Rust codebase that targets all three desktop platforms.",
  },
  {
    icon: Users,
    title: "Every provider, no setup",
    body: "Gmail, Outlook, Microsoft 365, iCloud, Yahoo, Fastmail, Proton Bridge or any IMAP server. Gmail and Outlook sign in through your browser; for anything else, type your address and password and Freyr finds the servers.",
    tag: "New",
  },
  {
    icon: RefreshCw,
    title: "Smart sync",
    body: "Incremental updates through each provider's native sync: Gmail History, Graph delta queries, IMAP CONDSTORE. Bodies load only when you open them.",
    tag: "Delta sync",
  },
  {
    icon: Bell,
    title: "Tray, notifications, sounds",
    body: "Lives in the system tray with an unread badge. Closing the window keeps it there, it can start at login, and new mail brings a notification and a sound you pick.",
  },
  {
    icon: Download,
    title: "Updates itself",
    body: "New releases download in the background and are checked against an Ed25519 signature before they replace the app. No installer, no admin rights; the new version takes over quietly while Freyr is in the tray.",
    tag: "Signed",
  },
  {
    icon: Blocks,
    title: "Free extensions",
    body: "A built-in marketplace of free add-ons, starting with Privacy Blur. Install with one click; the catalog updates live.",
  },
  {
    icon: Keyboard,
    title: "Keyboard-first",
    body: "Move, archive, star, reply, compose and search without reaching for the mouse. Ctrl+, opens Settings, Ctrl+Shift+X opens Extensions.",
  },
  {
    icon: SunMoon,
    title: "Dark and light themes",
    body: "Calm Delta-inspired themes set in IBM Plex Sans with Lucide icons. Press t to switch. A “What's new” panel shows the release notes for each version.",
  },
];

export function Features() {
  const theme = useTheme();

  return (
    <Section
      id="features"
      eyebrow="Features"
      title="A focused desktop client for your mail."
      lead="Freyr does one job: reading and answering your email on the desktop, without a browser tab in the way."
    >
      <ul className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
        {FEATURES.map(({ icon: Icon, title, body, tag }) => (
          <li key={title} className="flex">
            <SpotlightCard
              theme={theme}
              spotlightColor="var(--accent)"
              intensity={theme === "dark" ? 0.12 : 0.35}
              spotlightSize={260}
              borderGlow={0.5}
              flare={false}
              className="flex w-full flex-col rounded-xl! p-6!"
              style={
                {
                  "--spotlight-card-surface": "var(--panel)",
                  "--spotlight-card-border": "var(--border)",
                  "--spotlight-card-shadow": "none",
                } as CSSProperties
              }
            >
              <div className="mb-5 flex items-center justify-between">
                <span className="grid size-9 place-items-center rounded-lg border border-line-strong bg-surface text-accent">
                  <Icon size={17} strokeWidth={1.75} aria-hidden="true" />
                </span>
                {tag ? (
                  <span className="rounded border border-line px-1.5 py-0.5 text-[11px] text-placeholder">{tag}</span>
                ) : null}
              </div>
              <h3 className="text-[15px] font-semibold text-fg">{title}</h3>
              <p className="mt-2 text-[14px] leading-relaxed text-muted">{body}</p>
            </SpotlightCard>
          </li>
        ))}
      </ul>
    </Section>
  );
}
