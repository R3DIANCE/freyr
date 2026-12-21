import { useEffect, type ReactNode } from "react";
import { Background } from "../components/Background";
import { Nav } from "../sections/Nav";
import { Footer } from "../sections/Footer";
import { toggleTheme } from "../lib/theme";
import { isTypingOrModified } from "../lib/keys";
import { useReducedMotion } from "../lib/useReducedMotion";

/** Legal pages live one folder below the landing page (privacy/, terms/). */
export const HOME = "../";

export type LegalSection = { id: string; title: string; body: ReactNode };

type Props = {
  eyebrow: string;
  title: string;
  updated: string;
  intro: ReactNode;
  sections: LegalSection[];
};

/** Shell for a standalone legal document: nav, title block, table of contents, numbered sections, footer. */
export function LegalPage({ eyebrow, title, updated, intro, sections }: Props) {
  const reduced = useReducedMotion();
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (isTypingOrModified(e) || e.repeat) return;
      if (e.key === "t" || e.key === "T") toggleTheme();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <>
      <a
        href="#main"
        className="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-50 focus:rounded-md focus:bg-panel focus:px-3 focus:py-2 focus:text-fg"
      >
        Skip to content
      </a>
      <Background key={`bg-${reduced}`} />
      <Nav home={HOME} />
      <main id="main" className="relative isolate">
        <div className="mx-auto max-w-6xl px-5 py-16 sm:px-8 sm:py-24">
          <header className="max-w-3xl">
            <p className="mb-3 text-[12px] font-medium uppercase tracking-[0.08em] text-accent">{eyebrow}</p>
            <h1 className="text-[32px] font-semibold leading-tight tracking-tight text-fg sm:text-[40px]">{title}</h1>
            <p className="mt-3 text-[13px] text-placeholder">
              Last updated <time dateTime={updated}>{formatDate(updated)}</time>
            </p>
            <div className="legal mt-6 text-[15px]">{intro}</div>
          </header>

          <div className="mt-14 grid gap-12 lg:grid-cols-[220px_1fr] lg:gap-16">
            <nav aria-label="On this page" className="lg:sticky lg:top-24 lg:self-start">
              <h2 className="mb-3 text-[11px] uppercase tracking-[0.08em] text-placeholder">On this page</h2>
              <ol className="space-y-2 text-[13px]">
                {sections.map((s, i) => (
                  <li key={s.id} className="flex gap-2">
                    <span className="tabular-nums text-placeholder">{i + 1}.</span>
                    <a href={`#${s.id}`} className="text-muted transition-colors hover:text-fg">
                      {s.title}
                    </a>
                  </li>
                ))}
              </ol>
            </nav>

            <article className="max-w-3xl rounded-2xl border border-line bg-bg/85 p-6 backdrop-blur-sm sm:p-10">
              {sections.map((s, i) => (
                <section key={s.id} id={s.id} aria-labelledby={`${s.id}-title`} className="scroll-mt-24 border-line [&+&]:mt-10 [&+&]:border-t [&+&]:pt-10">
                  <h2 id={`${s.id}-title`} className="text-[19px] font-semibold tracking-tight text-fg">
                    <span className="mr-2 tabular-nums text-accent">{i + 1}.</span>
                    {s.title}
                  </h2>
                  <div className="legal mt-4 text-[14.5px]">{s.body}</div>
                </section>
              ))}
            </article>
          </div>
        </div>
      </main>
      <Footer home={HOME} />
    </>
  );
}

function formatDate(iso: string): string {
  return new Date(`${iso}T00:00:00Z`).toLocaleDateString("en-US", { year: "numeric", month: "long", day: "numeric", timeZone: "UTC" });
}

/** External link that opens in a new tab. */
export function Ext({ href, children }: { href: string; children: ReactNode }) {
  return (
    <a href={href} target="_blank" rel="noreferrer">
      {children}
    </a>
  );
}
