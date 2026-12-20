import { EyeOff, FileCode2, KeyRound, ShieldCheck, type LucideIcon } from "lucide-react";
import { Section } from "../components/Section";

type Point = { icon: LucideIcon; title: string; body: string };

const POINTS: Point[] = [
  {
    icon: ShieldCheck,
    title: "Google OAuth 2.0 with PKCE",
    body: "Sign-in uses the OAuth 2.0 authorization-code flow with PKCE, and Google redirects back to a loopback address on your own machine.",
  },
  {
    icon: KeyRound,
    title: "Tokens in the OS keychain",
    body: "Refresh tokens are stored by your operating system's credential store, never in plain files on disk.",
  },
  {
    icon: EyeOff,
    title: "Plain text, no trackers",
    body: "Messages render as plain text. Remote images, tracking pixels and other third-party content are never loaded.",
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
      lead="Freyr signs in with Google's standard OAuth flow, keeps credentials where your operating system keeps its secrets, and never loads remote content on a sender's behalf."
      className="bg-panel/40"
    >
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
            <div className="border-b border-line px-4 py-2.5 text-[12px] text-placeholder">where refresh tokens live</div>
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
