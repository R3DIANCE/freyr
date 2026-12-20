import { useEffect } from "react";
import { Background } from "./components/Background";
import { Nav } from "./sections/Nav";
import { Hero } from "./sections/Hero";
import { Features } from "./sections/Features";
import { Extensions } from "./sections/Extensions";
import { Privacy } from "./sections/Privacy";
import { Shortcuts } from "./sections/Shortcuts";
import { BuildFromSource } from "./sections/BuildFromSource";
import { Footer } from "./sections/Footer";
import { toggleTheme } from "./lib/theme";
import { isTypingOrModified } from "./lib/keys";
import { useReducedMotion } from "./lib/useReducedMotion";

export default function App() {
  // Effects read the motion setting when they start; remount them when it flips.
  const reduced = useReducedMotion();
  // Like the app itself: `t` toggles the theme.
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
      <Nav />
      <main key={`main-${reduced}`} id="main" className="relative isolate">
        <Hero />
        <Features />
        <Extensions />
        <Privacy />
        <Shortcuts />
        <BuildFromSource />
      </main>
      <Footer />
    </>
  );
}
