import { Download } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { RELEASES_URL } from "../config";
import { OS_NAME, TARGETS, detectOs, detectTarget, type Os, type Target } from "../lib/platform";
import { knownVersion, useLatestRelease, type LatestRelease } from "../lib/useLatestRelease";
import { OsIcon } from "./OsIcon";

function formatSize(bytes: number) {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/** Direct link to a target's archive in the latest release, if it's published. */
function assetFor(release: LatestRelease | null, target: Target) {
  return release ? release.assets[target.asset(release.tag)] : undefined;
}

/**
 * Hero download: detects Windows / macOS / Linux and links straight to that
 * platform's archive in the latest release, with the other builds below.
 */
export function DownloadButton({ children }: { children?: ReactNode }) {
  const [os] = useState<Os | null>(() => detectOs());
  const [target, setTarget] = useState<Target | null>(() =>
    os === "windows" ? TARGETS[0]! : os === "linux" ? TARGETS[3]! : os === "macos" ? TARGETS[1]! : null,
  );
  const release = useLatestRelease();
  const version = knownVersion(release);

  useEffect(() => {
    if (os) void detectTarget(os).then(setTarget);
  }, [os]);

  const asset = target ? assetFor(release, target) : undefined;
  const href = asset?.url ?? RELEASES_URL;
  const kind = target?.id.includes("windows") ? "ZIP" : "tar.gz";
  const others = TARGETS.filter((t) => t.id !== target?.id);

  return (
    <div className="flex w-full flex-col gap-3 sm:w-auto">
      <div className="flex flex-col gap-3 sm:flex-row">
      <a
        href={href}
        target={asset ? undefined : "_blank"}
        rel="noreferrer"
        download={asset ? "" : undefined}
        title={target ? `Freyr ${version ? `v${version} ` : ""}for ${target.label}` : "All downloads on GitHub Releases"}
        className="group inline-flex h-11 items-center justify-center gap-2.5 rounded-md bg-accent pl-4 pr-2 text-[14px] font-medium text-accent-fg transition-[filter,transform] hover:brightness-110 active:translate-y-px"
      >
        {os ? <OsIcon os={os} size={17} /> : <Download size={16} aria-hidden="true" />}
        <span>{os ? `Download for ${OS_NAME[os]}` : "Download"}</span>
        {version ? (
          <span className="rounded bg-accent-fg/15 px-1.5 py-0.5 text-[11.5px] font-semibold tabular-nums">v{version}</span>
        ) : null}
      </a>
      {children}
      </div>

      <p className="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-[12px] text-placeholder">
        {asset && target ? (
          <span>
            {target.label} · {kind} · {formatSize(asset.size)}
          </span>
        ) : (
          <span>Windows · macOS · Linux</span>
        )}
        <span aria-hidden="true">·</span>
        <span className="inline-flex flex-wrap items-center gap-x-2.5 gap-y-1">
          {(target ? others : TARGETS).map((t) => {
            const a = assetFor(release, t);
            return (
              <a
                key={t.id}
                href={a?.url ?? RELEASES_URL}
                target={a ? undefined : "_blank"}
                rel="noreferrer"
                title={a ? `${t.label} · ${formatSize(a.size)}` : t.label}
                className="inline-flex items-center gap-1 text-muted transition-colors hover:text-fg"
              >
                <OsIcon os={t.os} size={12} />
                {t.os === "macos" ? (t.id.startsWith("aarch64") ? "Apple silicon" : "Intel Mac") : OS_NAME[t.os]}
              </a>
            );
          })}
        </span>
      </p>
      <p className="text-[12px] text-placeholder">Updates itself afterwards, signed and verified.</p>
    </div>
  );
}
