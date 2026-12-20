import { useState } from "react";
import { Check, Copy } from "lucide-react";
import { Section } from "../components/Section";
import { CLONE_URL } from "../config";

const COMMANDS = [`git clone ${CLONE_URL}`, "cd freyr", "cargo run --release"];

export function BuildFromSource() {
  const [copied, setCopied] = useState(false);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(COMMANDS.join("\n"));
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      /* clipboard unavailable (insecure context); the text stays selectable */
    }
  };

  return (
    <Section
      id="build"
      eyebrow="Build from source"
      title="Three commands to a running app."
      lead={
        <>
          You need a current stable Rust toolchain (<code className="font-mono text-[13px] text-fg">rustup update stable</code>).
          On Windows, also install the MSVC build tools. The first build compiles a few hundred crates, so give it a minute.
        </>
      }
    >
      <div className="grid max-w-5xl items-start gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,0.9fr)]">
      <div className="overflow-hidden rounded-xl border border-line bg-panel">
        <div className="flex items-center justify-between border-b border-line px-4 py-2">
          <div className="flex items-center gap-1.5" aria-hidden="true">
            <span className="size-2.5 rounded-full bg-line-strong" />
            <span className="size-2.5 rounded-full bg-line-strong" />
            <span className="size-2.5 rounded-full bg-line-strong" />
          </div>
          <span className="text-[12px] text-placeholder">terminal</span>
          <button
            type="button"
            onClick={copy}
            className="inline-flex h-7 items-center gap-1.5 rounded-md border border-line px-2 text-[12px] text-muted transition-colors hover:border-line-strong hover:text-fg"
            aria-label={copied ? "Copied to clipboard" : "Copy commands to clipboard"}
          >
            {copied ? <Check size={13} className="text-success" aria-hidden="true" /> : <Copy size={13} aria-hidden="true" />}
            {copied ? "Copied" : "Copy"}
          </button>
        </div>
        <pre className="overflow-x-auto px-5 py-5 font-mono text-[13.5px] leading-7">
          <code>
            {COMMANDS.map((cmd) => (
              <span key={cmd} className="block">
                <span className="select-none text-placeholder">$ </span>
                <span className="text-fg">{cmd}</span>
              </span>
            ))}
          </code>
        </pre>
      </div>
      <BuildDetails />
      </div>
    </Section>
  );
}

const SETTINGS = [
  { os: "Windows", path: "%APPDATA%\\Freyr" },
  { os: "macOS", path: "~/Library/Application Support/Freyr" },
  { os: "Linux", path: "~/.config/Freyr" },
];

const code = "font-mono text-[12.5px] text-fg";

/** Where things end up after `cargo run --release`. */
function BuildDetails() {
  return (
    <dl className="divide-y divide-line overflow-hidden rounded-xl border border-line bg-panel text-[13.5px]">
      <div className="px-4 py-3.5">
        <dt className="text-placeholder">Binary</dt>
        <dd className="mt-1">
          <code className={code}>target/release/freyr</code>
          <span className="text-placeholder"> (</span>
          <code className={code}>freyr.exe</code>
          <span className="text-placeholder"> on Windows)</span>
        </dd>
      </div>
      <div className="px-4 py-3.5">
        <dt className="text-placeholder">Google OAuth client</dt>
        <dd className="mt-1 flex flex-wrap gap-x-2 gap-y-1">
          <code className={code}>FREYR_CLIENT_ID</code>
          <code className={code}>FREYR_CLIENT_SECRET</code>
        </dd>
      </div>
      <div className="px-4 py-3.5">
        <dt className="text-placeholder">Settings folder</dt>
        <dd className="mt-1.5 space-y-1">
          {SETTINGS.map(({ os, path }) => (
            <div key={os} className="flex flex-wrap items-baseline justify-between gap-x-4">
              <span className="text-muted">{os}</span>
              <code className={code}>{path}</code>
            </div>
          ))}
        </dd>
      </div>
    </dl>
  );
}
