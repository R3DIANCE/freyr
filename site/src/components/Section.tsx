import type { ReactNode } from "react";

type Props = {
  id: string;
  eyebrow: string;
  title: ReactNode;
  lead?: ReactNode;
  children: ReactNode;
  className?: string;
};

/** Shared section shell: hairline top border, small eyebrow, heading, lead. */
export function Section({ id, eyebrow, title, lead, children, className = "" }: Props) {
  return (
    <section id={id} aria-labelledby={`${id}-title`} className={`border-t border-line ${className}`}>
      <div className="mx-auto max-w-6xl px-5 py-20 sm:px-8 sm:py-28">
        <p className="mb-3 text-[12px] font-medium uppercase tracking-[0.08em] text-accent">{eyebrow}</p>
        <h2 id={`${id}-title`} className="max-w-2xl text-[26px] font-semibold leading-tight tracking-tight text-fg sm:text-[32px]">
          {title}
        </h2>
        {lead ? <p className="mt-4 max-w-2xl text-[15px] text-muted">{lead}</p> : null}
        <div className="mt-12">{children}</div>
      </div>
    </section>
  );
}
