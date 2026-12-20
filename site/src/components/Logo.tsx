import { Mail } from "lucide-react";

export function Logo({ className = "" }: { className?: string }) {
  return (
    <span className={`inline-flex items-center gap-2 ${className}`}>
      <span className="grid size-6 place-items-center rounded-md border border-line-strong bg-panel text-accent">
        <Mail size={14} strokeWidth={2} aria-hidden="true" />
      </span>
      <span className="text-[14px] font-semibold tracking-tight text-fg">Freyr</span>
    </span>
  );
}
