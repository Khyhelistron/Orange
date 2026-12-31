// Animata "Toggle Switch" (MIT). Changed: the value comes from outside, and it has a name for screen readers.
import { cn } from "@/lib/utils";

export default function ToggleSwitch({ checked, onChange, label }: { checked: boolean; onChange: (value: boolean) => void; label: string }) {
  return (
    <label className="relative block shrink-0 cursor-pointer select-none rounded-pill has-focus-visible:outline-2 has-focus-visible:outline-offset-3 has-focus-visible:outline-primary">
      <input type="checkbox" role="switch" checked={checked} onChange={() => onChange(!checked)} aria-label={label} className="sr-only" />
      <div className={cn("block h-7 w-12 rounded-pill transition-colors duration-300", checked ? "bg-primary" : "bg-foreground/32")} />
      <div className={cn("absolute left-1 top-1 size-5 rounded-pill bg-white shadow-sm transition-transform duration-300 ease-[cubic-bezier(.3,1.5,.5,1)]", checked && "translate-x-5")} />
    </label>
  );
}
