#!/usr/bin/env bun
/**
 * Regenerates the app screenshots used by the README and the website
 * (site/src/assets/app-dark.webp, app-light.webp) from the sample-data build.
 *
 *   bun scripts/screenshots.ts
 *
 * Windows only: the window is captured with PrintWindow through bun:ffi, so it
 * works even when the window is covered and never touches the mouse.
 * The demo build goes to its own target dir (target/demo), so a normal build,
 * which would show real mail, can never be captured by mistake.
 * Set CARGO to use a specific cargo binary. WebP is written with sharp, a dev
 * dependency of the site (run `bun install` in site/ first).
 */
import { dlopen, FFIType, JSCallback, ptr } from "bun:ffi";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { mkdirSync } from "node:fs";

if (process.platform !== "win32") {
  console.error("screenshots.ts captures the window with Win32 APIs; run it on Windows.");
  process.exit(1);
}

const root = resolve(import.meta.dir, "..");
const demoDir = join(root, "target", "demo");
const exe = join(demoDir, "release", "freyr.exe");
const assets = join(root, "site", "src", "assets");
const sharp = createRequire(join(root, "site", "package.json"))("sharp") as typeof import("sharp");

// The window is 1296x808 including Windows' invisible 8px resize border on the
// left; the published image is the 1280x800 content.
const CROP = { left: 8, top: 0, width: 1280, height: 800 };

const { symbols: user32 } = dlopen("user32.dll", {
  SetProcessDpiAwarenessContext: { args: [FFIType.i64], returns: FFIType.bool },
  EnumWindows: { args: [FFIType.function, FFIType.i64], returns: FFIType.bool },
  GetWindowThreadProcessId: { args: [FFIType.ptr, FFIType.ptr], returns: FFIType.u32 },
  IsWindowVisible: { args: [FFIType.ptr], returns: FFIType.bool },
  GetWindowRect: { args: [FFIType.ptr, FFIType.ptr], returns: FFIType.bool },
  PrintWindow: { args: [FFIType.ptr, FFIType.ptr, FFIType.u32], returns: FFIType.bool },
  GetDC: { args: [FFIType.ptr], returns: FFIType.ptr },
  ReleaseDC: { args: [FFIType.ptr, FFIType.ptr], returns: FFIType.i32 },
});
const { symbols: gdi32 } = dlopen("gdi32.dll", {
  CreateCompatibleDC: { args: [FFIType.ptr], returns: FFIType.ptr },
  CreateCompatibleBitmap: { args: [FFIType.ptr, FFIType.i32, FFIType.i32], returns: FFIType.ptr },
  SelectObject: { args: [FFIType.ptr, FFIType.ptr], returns: FFIType.ptr },
  GetDIBits: {
    args: [FFIType.ptr, FFIType.ptr, FFIType.u32, FFIType.u32, FFIType.ptr, FFIType.ptr, FFIType.u32],
    returns: FFIType.i32,
  },
  DeleteObject: { args: [FFIType.ptr], returns: FFIType.bool },
  DeleteDC: { args: [FFIType.ptr], returns: FFIType.bool },
});

// Physical pixels, matching the app (which is per-monitor DPI aware).
user32.SetProcessDpiAwarenessContext(-4n); // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2

/** The visible top-level window of process `pid`, if it has one yet. */
function findWindow(pid: number): number | null {
  let found: number | null = null;
  const owner = new Uint32Array(1);
  const cb = new JSCallback(
    (hwnd: number) => {
      user32.GetWindowThreadProcessId(hwnd, ptr(owner));
      if (owner[0] === pid && user32.IsWindowVisible(hwnd)) {
        found = hwnd;
        return false; // stop
      }
      return true;
    },
    { args: [FFIType.ptr, FFIType.i64], returns: FFIType.bool },
  );
  user32.EnumWindows(cb.ptr, 0n);
  cb.close();
  return found;
}

/** Captures `hwnd` as top-down RGBA pixels. */
function capture(hwnd: number): { width: number; height: number; rgba: Buffer } {
  const rect = new Int32Array(4);
  if (!user32.GetWindowRect(hwnd, ptr(rect))) throw new Error("GetWindowRect failed");
  const [l, t, r, b] = rect;
  const width = r - l;
  const height = b - t;
  const screen = user32.GetDC(null);
  const dc = gdi32.CreateCompatibleDC(screen);
  const bmp = gdi32.CreateCompatibleBitmap(screen, width, height);
  try {
    gdi32.SelectObject(dc, bmp);
    // PW_RENDERFULLCONTENT: includes DirectComposition content (GPUI renders with DirectX).
    if (!user32.PrintWindow(hwnd, dc, 2)) throw new Error("PrintWindow failed");
    const info = new DataView(new ArrayBuffer(44)); // BITMAPINFOHEADER + one colour entry
    info.setUint32(0, 40, true);
    info.setInt32(4, width, true);
    info.setInt32(8, -height, true); // negative: top-down rows
    info.setUint16(12, 1, true); // planes
    info.setUint16(14, 32, true); // bits per pixel
    const bgra = Buffer.alloc(width * height * 4);
    const lines = gdi32.GetDIBits(dc, bmp, 0, height, ptr(bgra), ptr(info), 0);
    if (lines !== height) throw new Error(`GetDIBits returned ${lines} of ${height} rows`);
    for (let i = 0; i < bgra.length; i += 4) {
      const blue = bgra[i];
      bgra[i] = bgra[i + 2];
      bgra[i + 2] = blue;
      bgra[i + 3] = 255;
    }
    return { width, height, rgba: bgra };
  } finally {
    gdi32.DeleteObject(bmp);
    gdi32.DeleteDC(dc);
    user32.ReleaseDC(null, screen);
  }
}

const cargo = process.env.CARGO ?? "cargo";
const build = Bun.spawnSync(
  [cargo, "build", "--release", "-p", "freyr", "--features", "demo", "--target-dir", demoDir],
  { cwd: root, stdio: ["inherit", "inherit", "inherit"] },
);
if (build.exitCode !== 0) throw new Error("demo build failed");

mkdirSync(assets, { recursive: true });
for (const theme of ["dark", "light"] as const) {
  const app = Bun.spawn([exe], {
    // The "Photos from the weekend" sample: links, an image and RTL text.
    env: { ...process.env, FREYR_MESSAGE: "5", FREYR_THEME: theme },
    stdio: ["ignore", "ignore", "inherit"],
  });
  try {
    let hwnd: number | null = null;
    for (let i = 0; i < 50 && hwnd === null; i++) {
      await Bun.sleep(100);
      hwnd = findWindow(app.pid);
    }
    if (hwnd === null) throw new Error("Freyr's window did not appear (is another copy running?)");
    await Bun.sleep(2500); // first frames, fonts and the image
    const shot = capture(hwnd);
    const out = join(assets, `app-${theme}.webp`);
    await sharp(shot.rgba, { raw: { width: shot.width, height: shot.height, channels: 4 } })
      .extract({
        left: CROP.left,
        top: CROP.top,
        width: Math.min(CROP.width, shot.width - CROP.left),
        height: Math.min(CROP.height, shot.height - CROP.top),
      })
      .webp({ quality: 85 })
      .toFile(out);
    console.log(`wrote ${out}`);
  } finally {
    app.kill();
    await app.exited;
    await Bun.sleep(500); // let the single-instance lock go before the next launch
  }
}
