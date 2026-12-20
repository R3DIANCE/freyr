import { BadgeCheck, EyeOff, FileCode2, KeyRound, Mail, RadioTower, ScanEye, ShieldCheck, type LucideIcon } from "lucide-react";
import { Section } from "../components/Section";
import { GitHubMark } from "../components/GitHubMark";
import { useDownloads } from "../lib/useDownloads";
import { useActiveUsers } from "../lib/useActiveUsers";

/** A tiny bar chart of the last 24 hourly counts. */
function Sparkline({ values }: { values: number[] }) {
  if (values.length < 2) return null;
  const max = Math.max(1, ...values);
  return (
    <div className="mt-4 flex h-8 items-end gap-[2px]" aria-hidden="true">
      {values.map((v, i) => (
        <span
          key={i}
          className="flex-1 rounded-[2px] bg-accent/70"
          style={{ height: `${Math.max(6, (v / max) * 100)}%`, opacity: 0.35 + (0.65 * (i + 1)) / values.length }}
        />
      ))}
    </div>
  );
}

/** The headline promise: no tracking, one anonymous counter, and every place Freyr talks to. */
function NoTracking() {
  const downloads = useDownloads();
  const active = useActiveUsers();
  return (
    <div className="mb-14 overflow-hidden rounded-2xl border border-accent/40 bg-bg shadow-[0_0_0_1px_color-mix(in_oklab,var(--accent)_12%,transparent),0_30px_80px_-40px_color-mix(in_oklab,var(--accent)_45%,transparent)]">
      <div className="grid lg:grid-cols-[1.4fr_1fr]">
        <div className="p-6 sm:p-8">
          <p className="inline-flex items-center gap-2 rounded-full border border-accent/40 bg-accent/10 px-3 py-1 text-[12px] font-semibold text-accent">
            <RadioTower size={14} aria-hidden="true" />
            No tracking
          </p>
          <h3 className="mt-4 text-[22px] font-semibold leading-snug tracking-tight text-fg sm:text-[26px]">
            No analytics. No crash reports. No profiles. No Freyr account.
          </h3>
          <p className="mt-3 max-w-xl text-[14.5px] leading-relaxed text-muted">
            Freyr connects to exactly two places, and nothing else:
          </p>
          <ul className="mt-5 grid gap-3 sm:grid-cols-2">
            <li className="rounded-xl border border-line bg-panel p-4">
              <span className="flex items-center gap-2 text-[14px] font-semibold text-fg">
                <Mail size={16} className="text-accent" aria-hidden="true" />
                Your mail provider
              </span>
              <p className="mt-1.5 text-[13px] leading-relaxed text-muted">To sign in, sync, send and search your own mail.</p>
            </li>
            <li className="rounded-xl border border-line bg-panel p-4">
              <span className="flex items-center gap-2 text-[14px] font-semibold text-fg">
                <GitHubMark className="size-4 text-accent" />
                GitHub
              </span>
              <p className="mt-1.5 text-[13px] leading-relaxed text-muted">
                For updates, release notes and the extension catalog, plus one anonymous ping an hour for the user count.
              </p>
            </li>
          </ul>
          <p className="mt-5 max-w-xl text-[13px] leading-relaxed text-placeholder">
            The ping is Freyr's only telemetry. It downloads a 1-byte file from GitHub and sends no identifiers, settings
            or mail data. Turn it off in Settings → Privacy. Development builds never send it.
          </p>
        </div>
        <div className="flex flex-col justify-center border-t border-line bg-panel/60 p-6 sm:p-8 lg:border-l lg:border-t-0">
          <p className="inline-flex items-center gap-2 text-[12px] font-medium uppercase tracking-[0.08em] text-placeholder">
            <span className="relative flex size-2" aria-hidden="true">
              <span className="absolute inline-flex size-full animate-ping rounded-full bg-success opacity-60" />
              <span className="relative inline-flex size-2 rounded-full bg-success" />
            </span>
            Using Freyr now
          </p>
          <p className="mt-3 text-[40px] font-semibold leading-none tracking-tight tabular-nums text-fg">
            {active?.lastHour == null ? "—" : active.lastHour.toLocaleString("en-US")}
          </p>
          <p className="mt-1 text-[13px] text-muted">
            people in the last hour
            {active?.peak24h != null ? ` · peak today ${active.peak24h.toLocaleString("en-US")}` : ""}
          </p>
          <Sparkline values={active?.hourly ?? []} />
          <p className="mt-5 border-t border-line pt-4 text-[13px] text-muted">
            <span className="font-semibold tabular-nums text-fg">
              {downloads === null ? "—" : downloads.toLocaleString("en-US")}
            </span>{" "}
            downloads in total
          </p>
          <p className="mt-2 text-[12px] leading-relaxed text-placeholder">
            Both numbers come from GitHub's public counters, updated hourly. Anyone can check them.
          </p>
        </div>
      </div>
    </div>
  );
}

type Point = { icon: LucideIcon; title: string; body: string };

const POINTS: Point[] = [
  {
    icon: ShieldCheck,
    title: "OAuth 2.0 with PKCE",
    body: "Google and Microsoft sign-in uses the authorization-code flow with PKCE and redirects back to a loopback address on your own machine. Other providers use an app password.",
  },
  {
    icon: KeyRound,
    title: "Secrets in the OS keychain",
    body: "Refresh tokens and app passwords are kept in your operating system's credential store, never in plain files on disk.",
  },
  {
    icon: EyeOff,
    title: "Plain text, no trackers",
    body: "Messages render as plain text. Remote images, tracking pixels and other third-party content are never loaded.",
  },
  {
    icon: BadgeCheck,
    title: "Signed updates",
    body: "Each release binary is signed in CI with a key that never leaves GitHub's secret store. Freyr checks the signature against a key built into the app before installing anything.",
  },
  {
    icon: ScanEye,
    title: "Privacy Blur",
    body: "An optional extension that covers your inbox until you press and hold, so nobody reads over your shoulder.",
  },
  {
    icon: FileCode2,
    title: "Open source",
    body: "The source is Apache-2.0 licensed and on GitHub, so you can read exactly what the app does with your account.",
  },
];

const KEYCHAINS = [
  { os: "Windows", store: "Credential Manager" },
  { os: "macOS", store: "Keychain" },
  { os: "Linux", store: "Secret Service" },
];

const FLOW = [
  { step: "01", text: "Sign in with Google or Microsoft (OAuth 2.0 + PKCE), or an app password" },
  { step: "02", text: "Redirect back to a loopback address on your machine" },
  { step: "03", text: "Token or password saved to the OS keychain" },
  { step: "04", text: "Incremental sync straight from your provider: no Freyr server" },
];

export function Privacy() {
  return (
    <Section
      id="privacy"
      eyebrow="Security & privacy"
      title="Private by default."
      lead="No tracking. Freyr talks straight to your mail provider, with no Freyr server in between. It keeps credentials where your operating system keeps its secrets, never loads remote content on a sender's behalf, and only installs updates signed by the project."
      className="bg-panel/40"
    >
      <NoTracking />
      <div className="grid gap-12 lg:grid-cols-[1.15fr_1fr] lg:gap-16">
        <ul className="grid gap-x-10 gap-y-9 sm:grid-cols-2">
          {POINTS.map(({ icon: Icon, title, body }) => (
            <li key={title}>
              <Icon size={18} strokeWidth={1.75} className="text-accent" aria-hidden="true" />
              <h3 className="mt-3 text-[15px] font-semibold text-fg">{title}</h3>
              <p className="mt-1.5 text-[14px] leading-relaxed text-muted">{body}</p>
            </li>
          ))}
        </ul>

        <div className="space-y-4">
          <div className="overflow-hidden rounded-xl border border-line bg-bg">
            <div className="flex items-center justify-between border-b border-line px-4 py-2.5">
              <span className="text-[12px] text-placeholder">sign-in flow</span>
              <span className="inline-flex items-center gap-1.5 text-[11px] text-success">
                <span className="size-1.5 rounded-full bg-success" aria-hidden="true" />
                local
              </span>
            </div>
            <ol className="divide-y divide-line">
              {FLOW.map(({ step, text }) => (
                <li key={step} className="flex items-baseline gap-4 px-4 py-3">
                  <span className="text-[12px] font-medium tabular-nums text-purple">{step}</span>
                  <span className="text-[13.5px] text-fg">{text}</span>
                </li>
              ))}
            </ol>
          </div>

          <div className="overflow-hidden rounded-xl border border-line bg-bg">
            <div className="border-b border-line px-4 py-2.5 text-[12px] text-placeholder">where tokens and passwords live</div>
            <dl className="divide-y divide-line">
              {KEYCHAINS.map(({ os, store }) => (
                <div key={os} className="flex items-center justify-between px-4 py-3">
                  <dt className="text-[13.5px] text-muted">{os}</dt>
                  <dd className="text-[12.5px] text-fg">{store}</dd>
                </div>
              ))}
            </dl>
          </div>
        </div>
      </div>
    </Section>
  );
}
