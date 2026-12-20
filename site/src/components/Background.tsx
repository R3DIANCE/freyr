import { useSyncExternalStore } from "react";
import Aurora from "./Aurora";
import { useTheme } from "../lib/theme";
import { useReducedMotion } from "../lib/useReducedMotion";

/** Delta palette stops for the aurora, per theme. */
const STOPS = {
  dark: ["#74ADE8", "#B58DE3", "#5C78E2"],
  light: ["#5C78E2", "#B58DE3", "#74ADE8"],
} as const;

let webgl2: boolean | null = null;
function hasWebGL2(): boolean {
  if (webgl2 === null) {
    try {
      webgl2 = !!document.createElement("canvas").getContext("webgl2");
    } catch {
      webgl2 = false;
    }
  }
  return webgl2;
}
const noop = () => () => {};

/**
 * Fixed, full-page animated background behind every section.
 * - React Bits Aurora themed with Delta colours; follows the theme toggle.
 * - Rendered at half resolution (dpr 0.5, upscaled by the browser): it is a
 *   soft gradient, so this is invisible but ~4x cheaper than dpr 1 on laptops.
 *   Aurora itself stops drawing while the tab is hidden.
 * - Static CSS gradient when the user prefers reduced motion or WebGL2 is
 *   unavailable.
 * - A scrim on top keeps body text readable.
 */
export function Background() {
  const theme = useTheme();
  const reduced = useReducedMotion();
  const gl = useSyncExternalStore(noop, hasWebGL2, () => false);
  const animated = gl && !reduced;
  const dark = theme === "dark";

  return (
    <div aria-hidden="true" className="pointer-events-none fixed inset-0 -z-10 overflow-hidden">
      {/* Static fallback; also sits under the canvas while it starts up. */}
      <div className="bg-fallback absolute inset-0" />
      {animated ? (
        <Aurora
          colorStops={[...STOPS[theme]]}
          lightMode={!dark}
          amplitude={0.9}
          blend={0.6}
          height={0.5}
          speed={0.35}
          glow={0.5}
          brightness={dark ? 0.8 : 1}
          opacity={dark ? 0.42 : 0.4}
          mouseInteraction={false}
          intro={false}
          dpr={0.5}
          className="absolute inset-0"
        />
      ) : null}
      <div className="bg-scrim absolute inset-0" />
    </div>
  );
}
