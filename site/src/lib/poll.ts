import { useSyncExternalStore } from "react";

/**
 * Live values from GitHub, kept fresh while the page is open.
 *
 * - Shows the last value from this session at once, then refreshes on mount,
 *   every `everyMs` while the tab is visible, and when the tab comes back.
 * - `cache: "no-cache"` makes the browser revalidate with the ETag it already
 *   has, so unchanged data comes back as a small 304. Anonymous 304s still count
 *   against GitHub's 60 requests/hour per IP, so API polls run every 5 minutes:
 *   two requests each time (repo + releases) is 24/hour per open tab.
 * - When GitHub reports the limit is used up, all API polls pause until the
 *   reset time it sends.
 * - One poll per URL, shared by every component that reads it.
 */
let apiBlockedUntil = 0;

type Options<T> = {
  key: string;
  url: () => string | null;
  parse: (json: unknown) => T | null;
  everyMs: number;
  /** api.github.com (rate limited) rather than a static file. */
  api: boolean;
};

export function createPoll<T>(opts: Options<T>): () => T | null {
  let value: T | null = readSession<T>(opts.key);
  let serialized = value === null ? "" : JSON.stringify(value);
  let last = 0;
  let busy = false;
  let timer = 0;
  const subs = new Set<() => void>();

  async function tick() {
    const url = opts.url();
    if (!url || busy || document.hidden) return;
    if (opts.api && Date.now() < apiBlockedUntil) return;
    busy = true;
    try {
      const r = await fetch(url, {
        cache: "no-cache",
        headers: opts.api ? { Accept: "application/vnd.github+json" } : undefined,
      });
      if (opts.api) {
        const remaining = Number(r.headers.get("x-ratelimit-remaining") ?? NaN);
        const reset = Number(r.headers.get("x-ratelimit-reset") ?? NaN);
        if ((r.status === 403 || r.status === 429 || remaining === 0) && Number.isFinite(reset)) {
          apiBlockedUntil = reset * 1000;
        }
      }
      if (r.ok) {
        const next = opts.parse(await r.json());
        const s = next === null ? "" : JSON.stringify(next);
        if (next !== null && s !== serialized) {
          value = next;
          serialized = s;
          writeSession(opts.key, next);
          subs.forEach((f) => f());
        }
      }
      last = Date.now();
    } catch {
      /* offline or blocked: keep the last value */
    } finally {
      busy = false;
    }
  }

  const onVisible = () => {
    if (!document.hidden && Date.now() - last > opts.everyMs) void tick();
  };

  function subscribe(cb: () => void) {
    subs.add(cb);
    if (subs.size === 1) {
      void tick();
      timer = window.setInterval(() => void tick(), opts.everyMs);
      document.addEventListener("visibilitychange", onVisible);
    }
    return () => {
      subs.delete(cb);
      if (subs.size === 0) {
        window.clearInterval(timer);
        document.removeEventListener("visibilitychange", onVisible);
      }
    };
  }

  const get = () => value;
  return function usePoll() {
    return useSyncExternalStore(subscribe, get, () => null);
  };
}

function readSession<T>(key: string): T | null {
  try {
    return JSON.parse(sessionStorage.getItem(key) ?? "null") as T | null;
  } catch {
    return null;
  }
}

function writeSession(key: string, v: unknown) {
  try {
    sessionStorage.setItem(key, JSON.stringify(v));
  } catch {
    /* storage unavailable */
  }
}
