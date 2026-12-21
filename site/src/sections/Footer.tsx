import { Logo } from "../components/Logo";
import { LICENSE_URL, RELEASES_URL, REPO_URL } from "../config";

const linkCls = "text-muted transition-colors hover:text-fg";

/** `home` is the relative path to the landing page: "" on it, "../" on a subpage. */
export function Footer({ home = "" }: { home?: string }) {
  return (
    <footer className="border-t border-line">
      <div className="mx-auto grid max-w-6xl gap-10 px-5 py-14 text-[13px] sm:px-8 md:grid-cols-[1.4fr_1fr_1fr_1fr]">
        <div>
          <Logo />
          <p className="mt-4 max-w-sm text-placeholder">
            A native desktop mail client written in Rust. Released under the{" "}
            <a href={LICENSE_URL} target="_blank" rel="noreferrer" className="text-muted underline decoration-line-strong underline-offset-2 hover:text-fg">
              Apache License 2.0
            </a>
            .
          </p>
        </div>

        <nav aria-label="Project">
          <h2 className="mb-3 text-[11px] uppercase tracking-[0.08em] text-placeholder">Project</h2>
          <ul className="space-y-2">
            <li><a className={linkCls} href={REPO_URL} target="_blank" rel="noreferrer">Source code</a></li>
            <li><a className={linkCls} href={RELEASES_URL} target="_blank" rel="noreferrer">Releases</a></li>
            <li><a className={linkCls} href={`${REPO_URL}/issues`} target="_blank" rel="noreferrer">Issues</a></li>
          </ul>
        </nav>

        <nav aria-label="Legal">
          <h2 className="mb-3 text-[11px] uppercase tracking-[0.08em] text-placeholder">Legal</h2>
          <ul className="space-y-2">
            <li><a className={linkCls} href={`${home}privacy/`}>Privacy Policy</a></li>
            <li><a className={linkCls} href={`${home}terms/`}>Terms of Service</a></li>
            <li><a className={linkCls} href={LICENSE_URL} target="_blank" rel="noreferrer">License</a></li>
          </ul>
        </nav>

        <div>
          <h2 className="mb-3 text-[11px] uppercase tracking-[0.08em] text-placeholder">Built with</h2>
          <ul className="space-y-2">
            <li>
              <a className={linkCls} href="https://www.gpui.rs" target="_blank" rel="noreferrer">GPUI</a>
              <span className="text-placeholder"> by the Zed team</span>
            </li>
            <li>
              <a className={linkCls} href="https://rsms.me/inter/" target="_blank" rel="noreferrer">Inter</a>
              <span className="text-placeholder"> &amp; </span>
              <a className={linkCls} href="https://lucide.dev" target="_blank" rel="noreferrer">Lucide</a>
            </li>
            <li>
              <span className="text-placeholder">Site effects from </span>
              <a className={linkCls} href="https://reactbits.dev" target="_blank" rel="noreferrer">React Bits</a>
            </li>
          </ul>
        </div>
      </div>
      <div className="border-t border-line">
        <p className="mx-auto max-w-6xl px-5 py-6 text-[12px] leading-relaxed text-placeholder sm:px-8">
          Freyr is an independent open-source project and is not affiliated with, endorsed by, or sponsored by
          Google LLC, Microsoft Corporation, Apple Inc. or Zed Industries, Inc. Gmail, Outlook and iCloud are trademarks of their respective owners.
        </p>
      </div>
    </footer>
  );
}
