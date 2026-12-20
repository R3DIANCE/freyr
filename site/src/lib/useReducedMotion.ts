import { useSyncExternalStore } from "react";

/**
 * Site-wide motion preference.
 *
 * "auto" follows the OS (`prefers-reduced-motion`). Windows turns that on when
 * Settings → Accessibility → Visual effects → "Animation effects" is off (or
 * "Adjust for best performance" is picked), and every browser passes it on, so
 * many visitors get a still page without ever asking for one. The nav toggle
 * stores an explicit "on" / "off" that wins over the OS.
 */
export type MotionPref = "auto" | "on" | "off";

const QUERY = "(prefers-reduced-motion: reduce)";
const STORAGE_KEY = "freyr-motion";
const listeners = new Set<() => void>();

function readPref(): MotionPref {
  try {
    const v = localStorage.getItem(STORAGE_KEY);
    if (v === "on" || v === "off") return v;
  } catch {
    /* storage unavailable */
  }
  return "auto";
}

export function systemPrefersReduced(): boolean {
  return window.matchMedia?.(QUERY).matches ?? false;
}

/** Whether effects should be still right now (non-hook form, for effects). */
export function isReducedMotion(): boolean {
  const pref = readPref();
  return pref === "off" || (pref === "auto" && systemPrefersReduced());
}

function apply() {
  document.documentElement.dataset.motion = isReducedMotion() ? "reduce" : "full";
  listeners.forEach((l) => l());
}

export function setMotionPref(pref: MotionPref) {
  try {
    if (pref === "auto") localStorage.removeItem(STORAGE_KEY);
    else localStorage.setItem(STORAGE_KEY, pref);
  } catch {
    /* the toggle still works for this visit */
  }
  apply();
}

/** Flip the effective state; going back to what the OS says clears the override. */
export function toggleMotion() {
  const wantReduced = !isReducedMotion();
  setMotionPref(wantReduced === systemPrefersReduced() ? "auto" : wantReduced ? "off" : "on");
}

function subscribe(cb: () => void) {
  listeners.add(cb);
  const mql = window.matchMedia?.(QUERY);
  mql?.addEventListener("change", apply);
  return () => {
    listeners.delete(cb);
    mql?.removeEventListener("change", apply);
  };
}

export function useReducedMotion(): boolean {
  return useSyncExternalStore(subscribe, isReducedMotion, () => false);
}

/** True when the OS asks for reduced motion (to explain the toggle). */
export function useSystemReducedMotion(): boolean {
  return useSyncExternalStore(subscribe, systemPrefersReduced, () => false);
}
