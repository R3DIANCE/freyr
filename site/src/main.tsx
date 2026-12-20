import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
// Inter, self-hosted variable font (wght 100-900 + optical size axis).
import "@fontsource-variable/inter/opsz.css";
import App from "./App";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
