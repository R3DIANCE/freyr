import { useEffect, useRef, useState } from "react";
import { animate, useInView } from "motion/react";
import { ArrowUpRight, Star } from "lucide-react";
import { REPO_URL } from "../config";
import { useGitHubStars } from "../lib/useGitHubStars";
import { useTheme, type Theme } from "../lib/theme";
import { useReducedMotion } from "../lib/useReducedMotion";

/** Delta colours for the particles. */
const PALETTE: Record<Theme, { star: string; accent: string; dust: string }> = {
  dark: { star: "#DEC184", accent: "#74ADE8", dust: "#DEE0E2" },
  light: { star: "#A48819", accent: "#5C78E2", dust: "#58585A" },
};

const compact = (n: number) =>
  n < 1000 ? Math.round(n).toString() : `${(n / 1000).toFixed(1).replace(/\.0$/, "")}K`;

/**
 * GitHub stars card, after the one in the reactbits.dev feature grid: a small
 * night sky with twinkling, drifting particles, a horizon glow and a count-up
 * of the repository's stars. Falls back to "Star on GitHub" without a number.
 */
export function StarsCard() {
  const stars = useGitHubStars();
  const theme = useTheme();
  const reduced = useReducedMotion();
  const skyRef = useRef<HTMLDivElement>(null);
  const inView = useInView(skyRef, { once: true, amount: 0.4 });
  const [shown, setShown] = useState(0);

  useEffect(() => {
    if (stars === null || !inView) return;
    if (reduced) {
      setShown(stars);
      return;
    }
    const a = animate(0, stars, { duration: 1.6, ease: [0.16, 1, 0.3, 1], onUpdate: setShown });
    return () => a.stop();
  }, [stars, inView, reduced]);

  return (
    <article className="group relative isolate flex flex-col overflow-hidden rounded-[22px] border border-line bg-panel">
      <div ref={skyRef} className="stars-sky relative grid h-[220px] place-items-center overflow-hidden" aria-hidden="true">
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
      <div className="px-6 pb-6">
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
        <p className="text-[14px] leading-relaxed text-muted">Read the source, report a bug or contribute on GitHub.</p>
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
