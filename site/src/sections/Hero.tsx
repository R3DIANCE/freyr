import { ArrowUpRight, Download } from "lucide-react";
import BlurText from "../components/BlurText";
import ShinyText from "../components/ShinyText";
import { StagePreview } from "../components/StagePreview";
import { StarsCard } from "../components/StarsCard";
import { GitHubMark } from "../components/GitHubMark";
import { APP_VERSION, LATEST_RELEASE_URL, RELEASES_URL, REPO_URL } from "../config";
import { useTheme } from "../lib/theme";
import { useReducedMotion } from "../lib/useReducedMotion";
import darkShot from "../assets/app-dark.webp";
import lightShot from "../assets/app-light.webp";

const HEADLINE = "A native mail client, rendered on the GPU.";
const HEADLINE_CLS =
  "text-balance text-[36px] font-semibold leading-[1.1] tracking-[-0.02em] text-fg sm:text-[52px]";

export function Hero() {
  const theme = useTheme();
  const reduced = useReducedMotion();
  const dark = theme === "dark";

  return (
    <section id="top" aria-labelledby="hero-title" className="relative overflow-x-clip">
      {/* Faint grid behind the hero; the animated aurora lives in <Background />. */}
      <div aria-hidden="true" className="bg-grid pointer-events-none absolute inset-x-0 top-0 h-[640px] opacity-50" />

      <div className="relative mx-auto max-w-6xl px-5 pb-20 pt-20 sm:px-8 sm:pt-28">
        <div className="grid items-center gap-12 lg:grid-cols-[minmax(0,1fr)_340px] lg:gap-16">
        <div className="flex flex-col items-start text-left">
          <a
            href={LATEST_RELEASE_URL}
            target="_blank"
            rel="noreferrer"
            title={APP_VERSION ? `Freyr v${APP_VERSION}: latest release on GitHub` : "Releases on GitHub"}
            className="mb-7 inline-flex items-center gap-2 rounded-full border border-line bg-panel/70 py-1 pl-1 pr-3 text-[12px] backdrop-blur transition-colors hover:border-line-strong"
          >
            {APP_VERSION ? (
              <span className="rounded-full border border-line-strong bg-surface px-2 py-px text-[11px] font-medium tabular-nums text-accent">
                v{APP_VERSION}
              </span>
            ) : (
              <span className="ml-2 size-1.5 rounded-full bg-warning" aria-hidden="true" />
            )}
            <ShinyText
              text="Open source · Apache-2.0 · free extensions"
              color={dark ? "#ADB1B7" : "#58585A"}
              shineColor={dark ? "#DEE0E2" : "#242529"}
              speed={3}
              delay={2}
              disabled={reduced}
            />
          </a>

          {reduced ? (
            <h1 id="hero-title" className={`max-w-[640px] ${HEADLINE_CLS}`}>
              {HEADLINE}
            </h1>
          ) : (
            <>
              <h1 id="hero-title" className="sr-only">
                {HEADLINE}
              </h1>
              <div aria-hidden="true" className="max-w-[640px]">
                <BlurText
                  text={HEADLINE}
                  animateBy="words"
                  direction="top"
                  delay={60}
                  blur={8}
                  distance={16}
                  trigger="load"
                  className={`justify-start ${HEADLINE_CLS}`}
                />
              </div>
            </>
          )}

          <p className="mt-6 max-w-xl text-[16px] leading-relaxed text-muted sm:text-[17px]">
            Freyr is an open-source desktop client for Gmail, Outlook, iCloud and any IMAP account, written in Rust with{" "}
            <span className="text-fg">GPUI</span>, the UI framework from the makers of the Zed editor.
            Keyboard-first, plain-text and private by default, with signed in-app updates and free extensions.
          </p>

          <div className="mt-9 flex w-full flex-col gap-3 sm:w-auto sm:flex-row">
            <a
              href={RELEASES_URL}
              target="_blank"
              rel="noreferrer"
              className="inline-flex h-10 items-center justify-center gap-2 rounded-md bg-accent px-5 text-[14px] font-medium text-accent-fg transition-[filter,transform] hover:brightness-110 active:translate-y-px"
            >
              <Download size={16} aria-hidden="true" />
              Download
            </a>
            <a
              href={REPO_URL}
              target="_blank"
              rel="noreferrer"
              className="inline-flex h-10 items-center justify-center gap-2 rounded-md border border-line-strong bg-panel px-5 text-[14px] font-medium text-fg transition-colors hover:bg-surface hover:border-placeholder/60"
            >
              <GitHubMark className="size-4" />
              View on GitHub
              <ArrowUpRight size={14} className="text-placeholder" aria-hidden="true" />
            </a>
          </div>
          <p className="mt-4 text-[12px] text-placeholder">
            Windows · macOS · Linux. Updates itself, signed and verified.
          </p>
        </div>
        <StarsCard />
        </div>

        <figure className="relative mx-auto mt-16 max-w-5xl sm:mt-20">
          <StagePreview
            theme={theme}
            darkSrc={darkShot}
            lightSrc={lightShot}
            width={1280}
            height={800}
            reduced={reduced}
          />
          <figcaption className="mt-14 text-center text-[12px] text-placeholder">
            Screenshot with sample data.
            <span className="hidden sm:inline">
              {" "}Press <kbd className="kbd h-5! min-w-5! px-1.5! text-[11px]!">t</kbd> to see the other theme.
            </span>
          </figcaption>
        </figure>
      </div>
    </section>
  );
}
