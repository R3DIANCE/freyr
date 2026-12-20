// Bun's bundler turns asset imports into (hashed) URLs.
declare module "*.webp" {
  const src: string;
  export default src;
}

/** Replaced at build time by build.ts (see src/config.ts). */
declare const __APP_VERSION__: string | undefined;
/** Replaced at build time by build.ts; -1 when unknown. */
declare const __GITHUB_STARS__: number | undefined;
