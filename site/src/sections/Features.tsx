import { Cpu, Keyboard, Monitor, RefreshCw, SunMoon, Users, type LucideIcon } from "lucide-react";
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
    title: "Every mainstream provider",
    body: "Gmail, Outlook and Microsoft 365, iCloud, Yahoo, AOL, Fastmail, Zoho, GMX, Proton Bridge or any IMAP server. Add as many accounts as you like.",
  },
  {
    icon: RefreshCw,
    title: "Smart sync",
    body: "Incremental updates through each provider's native sync: Gmail History, Graph delta queries, IMAP CONDSTORE. Bodies load only when you open them.",
    tag: "Delta sync",
  },
  {
    icon: Keyboard,
    title: "Keyboard-first",
    body: "Move, archive, star, reply, compose and search without reaching for the mouse.",
  },
  {
    icon: SunMoon,
    title: "Dark and light themes",
    body: "Calm Delta-inspired themes set in IBM Plex Sans with Lucide icons. Press t to switch.",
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
