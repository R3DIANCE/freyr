import { useEffect, useRef, useState } from "react";
import { animate, useInView } from "motion/react";
import { ArrowUpRight, Download, Star } from "lucide-react";
import { REPO_URL } from "../config";
import { useGitHubStars } from "../lib/useGitHubStars";
import { useTheme, type Theme } from "../lib/theme";
import { useReducedMotion } from "../lib/useReducedMotion";
import { useDownloads } from "../lib/useDownloads";
import { useActiveUsers } from "../lib/useActiveUsers";

/** Delta colours for the particles. */
const PALETTE: Record<Theme, { star: string; accent: string; dust: string }> = {
  dark: { star: "#DEC184", accent: "#74ADE8", dust: "#DEE0E2" },
  light: { star: "#A48819", accent: "#5C78E2", dust: "#58585A" },
};

const compact = (n: number) =>
  n < 1000 ? Math.round(n).toString() : `${(n / 1000).toFixed(1).replace(/\.0$/, "")}K`;

/** A tiny bar chart of the last 24 hourly counts. */
function Sparkline({ values }: { values: number[] }) {
  if (values.length < 2) return null;
  const max = Math.max(1, ...values);
  return (
    <div className="mt-2 flex h-5 items-end gap-[2px]" aria-hidden="true">
      {values.map((v, i) => (
        <span
          key={i}
          className="flex-1 rounded-[1.5px] bg-accent/70"
          style={{ height: `${Math.max(10, (v / max) * 100)}%`, opacity: 0.35 + (0.65 * (i + 1)) / values.length }}
        />
      ))}
    </div>
  );
}

const fmt = (n: number | null | undefined) => (n == null ? "—" : n.toLocaleString("en-US"));

/**
 * Community panel: GitHub stars (a small night sky with twinkling particles and
 * a count-up, after the reactbits.dev feature card), plus people using Freyr in
 * the last hour and total downloads. All three are GitHub's public counters.
 */
export function StarsCard() {
  const stars = useGitHubStars();
  const downloads = useDownloads();
  const active = useActiveUsers();
  const theme = useTheme();
  const reduced = useReducedMotion();
  const skyRef = useRef<HTMLDivElement>(null);
  const inView = useInView(skyRef, { once: true, amount: 0.4 });
  const [shown, setShown] = useState(0);
  const shownRef = useRef(0);

  useEffect(() => {
    if (stars === null || !inView) return;
    if (reduced) {
      shownRef.current = stars;
      setShown(stars);
      return;
    }
    // Count up from zero the first time, then from the shown value when it changes live.
    const a = animate(shownRef.current, stars, {
      duration: shownRef.current ? 0.8 : 1.6,
      ease: [0.16, 1, 0.3, 1],
      onUpdate: (v) => {
        shownRef.current = v;
        setShown(v);
      },
    });
    return () => a.stop();
  }, [stars, inView, reduced]);

  return (
    <article className="group relative isolate flex flex-col overflow-hidden rounded-[22px] border border-line bg-panel">
      <div ref={skyRef} className="stars-sky relative grid h-[190px] place-items-center overflow-hidden" aria-hidden="true">
        <Particles theme={theme} reduced={reduced} />
        <div className="relative z-[2] flex flex-col items-center gap-2.5 pb-8">
          <span className="flex items-center gap-1.5 text-[13px] text-muted">
            <Star size={14} strokeWidth={1.6} />
            {stars === null ? "Open source" : "GitHub Stars"}
          </span>
          {stars === null ? (
            <strong className="text-[34px] font-medium leading-[1.1] tracking-[-0.04em] text-fg">Star on GitHub</strong>
          ) : (
            <strong className="text-[64px] font-medium leading-[1.08] tracking-[-0.07em] text-fg tabular-nums">
              {compact(shown)}
            </strong>
          )}
        </div>
        <div className="stars-horizon" />
      </div>
      <dl className="relative z-[2] grid grid-cols-2 border-y border-line">
        <div className="px-6 py-4">
          <dt className="flex items-center gap-2 text-[12px] text-muted">
            <span className="relative flex size-2" aria-hidden="true">
              <span className="absolute inline-flex size-full animate-ping rounded-full bg-success opacity-60" />
              <span className="relative inline-flex size-2 rounded-full bg-success" />
            </span>
            Using Freyr now
          </dt>
          <dd className="mt-1 text-[26px] font-medium leading-tight tracking-[-0.04em] tabular-nums text-fg">
            {fmt(active?.lastHour)}
          </dd>
          <Sparkline values={active?.hourly ?? []} />
        </div>
        <div className="border-l border-line px-6 py-4">
          <dt className="flex items-center gap-2 text-[12px] text-muted">
            <Download size={13} strokeWidth={1.8} aria-hidden="true" />
            Downloads
          </dt>
          <dd className="mt-1 text-[26px] font-medium leading-tight tracking-[-0.04em] tabular-nums text-fg">
            {fmt(downloads)}
          </dd>
        </div>
      </dl>
      <div className="px-6 pb-5 pt-2">
        <h3 className="text-[16px] font-medium tracking-[-0.02em]">
          <a
            href={REPO_URL}
            target="_blank"
            rel="noreferrer"
            className="flex items-center justify-between py-2 text-fg after:absolute after:inset-0 after:content-['']"
          >
            {stars === null ? "Star Freyr on GitHub" : `${stars.toLocaleString("en-US")} stars on GitHub`}
            <ArrowUpRight
              size={17}
              className="text-placeholder transition-transform duration-300 group-hover:translate-x-0.5 group-hover:text-fg"
              aria-hidden="true"
            />
          </a>
        </h3>
        <p className="text-[13px] leading-relaxed text-muted">
          Live from GitHub's public counters: people in the last hour (one anonymous ping per app, hourly) and release downloads.
        </p>
      </div>
    </article>
  );
}

type P = { x: number; y: number; r: number; tw: number; ph: number; vy: number; c: 0 | 1 | 2 };

/** Canvas star particles: twinkle + slow upward drift. Pauses offscreen / hidden; static with reduced motion. */
function Particles({ theme, reduced }: { theme: Theme; reduced: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const colors = PALETTE[theme];
    const pick = [colors.dust, colors.star, colors.accent];
    let w = 0;
    let h = 0;
    let parts: P[] = [];
    let raf = 0;
    let visible = false;
    let last = 0;

    const seed = () => {
      const count = Math.round((w * h) / 1400);
      parts = Array.from({ length: count }, () => {
        const roll = Math.random();
        return {
          x: Math.random() * w,
          y: Math.random() * h,
          r: Math.random() * 0.9 + 0.35,
          tw: Math.random() * 1.6 + 0.6,
          ph: Math.random() * Math.PI * 2,
          vy: Math.random() * 4 + 2,
          c: roll < 0.12 ? 1 : roll < 0.2 ? 2 : 0,
        };
      });
    };

    const resize = () => {
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      w = canvas.clientWidth;
      h = canvas.clientHeight;
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      seed();
      draw(0);
    };

    const draw = (t: number) => {
      ctx.clearRect(0, 0, w, h);
      for (const p of parts) {
        const tw = reduced ? 0.7 : 0.45 + 0.55 * (0.5 + 0.5 * Math.sin(t * p.tw + p.ph));
        ctx.globalAlpha = (p.c === 0 ? 0.55 : 0.9) * tw;
        ctx.fillStyle = pick[p.c];
        ctx.beginPath();
        ctx.arc(p.x, p.y, p.c === 1 ? p.r + 0.35 : p.r, 0, Math.PI * 2);
        ctx.fill();
        if (p.c === 1 && tw > 0.85) {
          // brief sparkle cross on the brightest yellow stars
          ctx.globalAlpha = (tw - 0.85) * 3;
          ctx.fillRect(p.x - 2.5, p.y - 0.25, 5, 0.5);
          ctx.fillRect(p.x - 0.25, p.y - 2.5, 0.5, 5);
        }
      }
      ctx.globalAlpha = 1;
    };

    const frame = (now: number) => {
      raf = 0;
      if (!visible || document.hidden) return;
      const dt = last ? Math.min(0.05, (now - last) / 1000) : 0;
      last = now;
      for (const p of parts) {
        p.y -= p.vy * dt;
        if (p.y < -2) {
          p.y = h + 2;
          p.x = Math.random() * w;
        }
      }
      draw(now / 1000);
      raf = requestAnimationFrame(frame);
    };
    const start = () => {
      if (reduced || raf || !visible || document.hidden) return;
      last = 0;
      raf = requestAnimationFrame(frame);
    };

    const ro = new ResizeObserver(resize);
    ro.observe(canvas);
    const io = new IntersectionObserver(([e]) => {
      visible = e.isIntersecting;
      if (visible) start();
    });
    io.observe(canvas);
    const onVis = () => start();
    document.addEventListener("visibilitychange", onVis);
    resize();

    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
      io.disconnect();
      document.removeEventListener("visibilitychange", onVis);
    };
  }, [theme, reduced]);

  return (
    <canvas
      ref={ref}
      className="absolute inset-0 h-full w-full [mask-image:radial-gradient(ellipse_at_center,transparent_22%,#000_75%)]"
    />
  );
}
