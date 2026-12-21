import { StrictMode, type ReactNode } from "react";
import { createRoot, hydrateRoot } from "react-dom/client";

/** Hydrates the prerendered page (production build) or renders it fresh (dev server). */
export function mount(page: ReactNode) {
  const root = document.getElementById("root")!;
  const tree = <StrictMode>{page}</StrictMode>;
  if (root.hasChildNodes()) hydrateRoot(root, tree);
  else createRoot(root).render(tree);
}
