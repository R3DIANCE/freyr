/** The visitor's desktop platform, for the Download button. */

export type Os = "windows" | "macos" | "linux";

export type Target = {
  id: string;
  os: Os;
  label: string;
  /** Asset name in a release, given its tag (e.g. "v0.3.1"). */
  asset: (tag: string) => string;
};

export const TARGETS: Target[] = [
  { id: "x86_64-pc-windows-msvc", os: "windows", label: "Windows", asset: (t) => `freyr-${t}-x86_64-pc-windows-msvc.zip` },
  { id: "aarch64-apple-darwin", os: "macos", label: "macOS (Apple silicon)", asset: (t) => `freyr-${t}-aarch64-apple-darwin.tar.gz` },
  { id: "x86_64-apple-darwin", os: "macos", label: "macOS (Intel)", asset: (t) => `freyr-${t}-x86_64-apple-darwin.tar.gz` },
  { id: "x86_64-unknown-linux-gnu", os: "linux", label: "Linux", asset: (t) => `freyr-${t}-x86_64-unknown-linux-gnu.tar.gz` },
];

export const OS_NAME: Record<Os, string> = { windows: "Windows", macos: "macOS", linux: "Linux" };

type UAData = {
  platform?: string;
  mobile?: boolean;
  getHighEntropyValues?: (hints: string[]) => Promise<{ architecture?: string }>;
};

function uaData(): UAData | undefined {
  return (navigator as Navigator & { userAgentData?: UAData }).userAgentData;
}

/** Desktop OS from the browser, or null on phones, tablets and unknown systems. */
export function detectOs(): Os | null {
  if (typeof navigator === "undefined") return null;
  const data = uaData();
  if (data?.mobile) return null;
  const hint = `${data?.platform ?? ""} ${navigator.platform ?? ""} ${navigator.userAgent}`.toLowerCase();
  if (/android|iphone|ipad|ipod/.test(hint)) return null;
  // iPadOS reports "Macintosh" but has touch.
  if (/mac/.test(hint) && navigator.maxTouchPoints > 1) return null;
  if (/win/.test(hint)) return "windows";
  if (/mac/.test(hint)) return "macos";
  if (/linux|x11|cros/.test(hint)) return "linux";
  return null;
}

/**
 * The build for this machine. On macOS, Chromium browsers can tell Apple silicon
 * from Intel; Safari and Firefox can't, so Apple silicon (every Mac since 2020)
 * is the default and Intel is offered next to it.
 */
export async function detectTarget(os: Os): Promise<Target> {
  const pick = (id: string) => TARGETS.find((t) => t.id === id)!;
  if (os === "windows") return pick("x86_64-pc-windows-msvc");
  if (os === "linux") return pick("x86_64-unknown-linux-gnu");
  try {
    const arch = (await uaData()?.getHighEntropyValues?.(["architecture"]))?.architecture;
    if (arch === "x86") return pick("x86_64-apple-darwin");
  } catch {
    /* hint refused */
  }
  return pick("aarch64-apple-darwin");
}
