import { useReleases } from "./releases";

/** Total archive downloads over all releases (GitHub's public counter), kept live. */
export function useDownloads(): number | null {
  return useReleases()?.downloads ?? null;
}
