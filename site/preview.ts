/**
 * Serves dist/ the way GitHub Pages will: under BASE_PATH, with 404.html for
 * unknown paths.
 *
 *   bun run preview.ts            # http://localhost:4173/freyr/
 *   PORT=8080 bun run preview.ts
 */
import { join, normalize } from "node:path";
import { BASE_PATH } from "./src/config.ts";

const root = join(import.meta.dir, "dist");
const base = process.env.BASE_PATH ?? BASE_PATH;
const port = Number(process.env.PORT ?? 4173);

const server = Bun.serve({
  port,
  async fetch(req) {
    const { pathname } = new URL(req.url);
    if (pathname === "/" && base !== "/") return Response.redirect(base, 302);
    if (!pathname.startsWith(base)) return notFound();

    let rel = decodeURIComponent(pathname.slice(base.length));
    if (rel === "" || rel.endsWith("/")) rel += "index.html";
    const path = normalize(join(root, rel));
    if (!path.startsWith(root)) return notFound();

    const file = Bun.file(path);
    return (await file.exists()) ? new Response(file) : notFound();
  },
});

async function notFound() {
  const page = Bun.file(join(root, "404.html"));
  return new Response((await page.exists()) ? page : "Not found", {
    status: 404,
    headers: { "content-type": "text/html; charset=utf-8" },
  });
}

console.log(`Previewing dist/ at ${server.url.href.replace(/\/$/, "")}${base}`);
