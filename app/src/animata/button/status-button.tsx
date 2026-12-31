// Animata "Status Button" (MIT). Changed: the state comes from outside instead of a demo timer, own colours.
import { AnimatePresence, motion } from "motion/react";
import { cn } from "@/lib/utils";

export default function StatusButton({ label, icon, busy, tone = "main", onClick, className }: { label: string; icon?: React.ReactNode; busy?: boolean; tone?: "main" | "ink" | "soft"; onClick: () => void; className?: string }) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={busy}
      className={cn(
        "relative h-16 shrink-0 overflow-hidden rounded-pill px-10 text-xl font-bold tracking-[-.01em] transition-[background-color,scale,box-shadow] duration-200 active:scale-97 disabled:cursor-default",
        tone === "main" ? "bg-primary text-on hover:bg-primary-hover" : tone === "ink" ? "bg-foreground text-background hover:bg-foreground/88" : "flat text-foreground",
        className,
      )}
    >
      <AnimatePresence mode="wait" initial={false}>
        <motion.span key={label} initial={{ opacity: 0, y: -15 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: 15 }} transition={{ duration: 0.09 }} className="flex items-center justify-center gap-3 whitespace-nowrap">
          {icon}
          {label}
        </motion.span>
      </AnimatePresence>
    </button>
  );
}
