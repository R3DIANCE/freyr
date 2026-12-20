import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import {
  animate,
  motion,
  useMotionTemplate,
  useMotionValue,
  useScroll,
  useSpring,
  useTransform,
} from "motion/react";
import type { Theme } from "../lib/theme";

type Props = {
  theme: Theme;
  darkSrc: string;
  lightSrc: string;
  width: number;
  height: number;
  reduced: boolean;
};

const SPRING = { stiffness: 120, damping: 18, mass: 0.6 };
/** Resting pose. Also the CSS fallback, so the window is visible and 3D even before JS runs. */
const REST_TILT = 8;

const altFor = (t: Theme) =>
  `The Freyr main window in the ${t} theme: a mailbox sidebar, the inbox message list and the reading pane.`;

/**
 * App screenshot presented "on stage", in the spirit of React Bits' Center
 * Stage tool (which exports media only, so this is CSS 3D + motion).
 *
 * Full motion: tilt that settles as you scroll, idle float, springy pointer
 * tilt with a moving glare, and a 3D flip between the dark and light shots.
 *
 * Reduced motion (e.g. Windows "Animation effects" off): no autonomous motion
 * (no scroll tilt, float or flip). The window keeps its static 3D pose, follows
 * the pointer gently (direct manipulation only), and cross-fades on theme change.
 *
 * The images are always rendered at full opacity in normal flow, so a failed or
 * skipped animation can never hide the preview.
 */
export function StagePreview({ theme, darkSrc, lightSrc, width, height, reduced }: Props) {
  const stageRef = useRef<HTMLDivElement>(null);
  const [finePointer, setFinePointer] = useState(false);
  const dark = theme === "dark";

  useEffect(() => {
    const mql = window.matchMedia("(hover: hover) and (pointer: fine)");
    const sync = () => setFinePointer(mql.matches);
    sync();
    mql.addEventListener("change", sync);
    return () => mql.removeEventListener("change", sync);
  }, []);

  // Scroll: starts tilted back and settles to the resting pose near the centre.
  const { scrollYProgress } = useScroll({ target: stageRef, offset: ["start end", "center center"] });
  const scrollTilt = useTransform(scrollYProgress, [0, 1], reduced ? [REST_TILT, REST_TILT] : [20, REST_TILT]);

  // Pointer tilt (springy) and glare position.
  const px = useMotionValue(0); // -0.5 .. 0.5
  const py = useMotionValue(0);
  const range = reduced ? 3 : 7;
  const tiltX = useSpring(useTransform(py, [-0.5, 0.5], [range, -range]), SPRING);
  const tiltY = useSpring(useTransform(px, [-0.5, 0.5], [-range * 1.3, range * 1.3]), SPRING);

  // Idle float (full motion only).
  const idleY = useMotionValue(0);
  const idleRot = useMotionValue(0);
  useEffect(() => {
    if (reduced) {
      idleY.set(0);
      idleRot.set(0);
      return;
    }
    const a = animate(idleY, [0, -8, 0], { duration: 7, ease: "easeInOut", repeat: Infinity });
    const b = animate(idleRot, [-1.2, 1.2, -1.2], { duration: 11, ease: "easeInOut", repeat: Infinity });
    return () => {
      a.stop();
      b.stop();
    };
  }, [reduced, idleY, idleRot]);

  const rotateX = useTransform(() => scrollTilt.get() + tiltX.get());
  const rotateY = useTransform(() => tiltY.get() + idleRot.get());

  // Theme flip (full motion only).
  const flip = useSpring(dark ? 0 : 180, { stiffness: 70, damping: 16 });
  useEffect(() => {
    if (reduced) flip.jump(0);
    else flip.set(dark ? 0 : 180);
  }, [dark, reduced, flip]);

  const glareX = useTransform(px, [-0.5, 0.5], [20, 80]);
  const glareY = useTransform(py, [-0.5, 0.5], [10, 60]);
  const glare = useMotionTemplate`radial-gradient(60% 50% at ${glareX}% ${glareY}%, rgba(255,255,255,0.10), transparent 70%)`;
  const shadowScale = useTransform(idleY, [-8, 0], [0.92, 1]);
  const shadowOpacity = useTransform(idleY, [-8, 0], [0.55, 0.8]);

  const onMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!finePointer) return;
    const r = e.currentTarget.getBoundingClientRect();
    px.set(Math.max(-0.5, Math.min(0.5, (e.clientX - r.left) / r.width - 0.5)));
    py.set(Math.max(-0.5, Math.min(0.5, (e.clientY - r.top) / r.height - 0.5)));
  };
  const onLeave = () => {
    px.set(0);
    py.set(0);
  };

  const frame = "rounded-xl border border-line-strong bg-panel p-1.5";
  const img = "block aspect-[16/10] h-auto w-full rounded-lg";

  return (
    <div
      ref={stageRef}
      data-stage
      className="relative [perspective:1800px] [perspective-origin:50%_30%]"
      onPointerMove={onMove}
      onPointerLeave={onLeave}
    >
      <Glow />
      {/* Floor shadow: grounds the floating window. */}
      <motion.div
        aria-hidden="true"
        className="pointer-events-none absolute inset-x-[8%] -bottom-10 h-16 rounded-[50%] bg-[var(--stage-shadow)] blur-2xl"
        style={{ scaleX: shadowScale, opacity: shadowOpacity }}
      />
      <motion.div
        className="relative [transform-style:preserve-3d] [transform:rotateX(8deg)] will-change-transform"
        style={{ rotateX, rotateY, y: idleY, transformOrigin: "50% 60%" }}
      >
        <motion.div className="relative [transform-style:preserve-3d]" style={{ rotateY: flip }}>
          {/* Front face (dark). In reduced motion both faces stay front-facing and cross-fade. */}
          <div
            className={`${frame} relative shadow-[0_50px_100px_-40px_rgba(0,0,0,0.7)] [backface-visibility:hidden] [-webkit-backface-visibility:hidden] transition-opacity duration-300`}
            style={reduced ? { opacity: dark ? 1 : 0 } : undefined}
            aria-hidden={!dark}
          >
            <img src={darkSrc} width={width} height={height} alt={altFor("dark")} className={img}
              fetchPriority={dark ? "high" : "low"} decoding="async" />
          </div>
          {/* Back face (light), pre-rotated so it reads correctly after the flip. */}
          <div
            className={`${frame} absolute inset-0 shadow-[0_50px_100px_-40px_rgba(0,0,0,0.35)] [backface-visibility:hidden] [-webkit-backface-visibility:hidden] transition-opacity duration-300`}
            style={reduced ? { opacity: dark ? 0 : 1 } : { transform: "rotateY(180deg)" }}
            aria-hidden={dark}
          >
            <img src={lightSrc} width={width} height={height} alt={altFor("light")} className={img}
              fetchPriority={dark ? "low" : "high"} decoding="async" />
          </div>
        </motion.div>
        {/* Glare that follows the pointer: a soft reflection on the glass. */}
        <motion.div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 rounded-xl mix-blend-screen"
          style={{ background: glare }}
        />
      </motion.div>
    </div>
  );
}

function Glow() {
  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute -inset-x-12 -top-12 bottom-0 -z-10 rounded-[40px] opacity-70 blur-3xl"
      style={{
        background:
          "radial-gradient(55% 45% at 50% 0%, color-mix(in srgb, var(--accent) 22%, transparent), transparent), radial-gradient(40% 35% at 80% 30%, color-mix(in srgb, var(--purple) 14%, transparent), transparent)",
      }}
    />
  );
}
