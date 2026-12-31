// The top of the window: the wordmark, the accounts and the pages.
import { cn } from "@/lib/utils";
import type { Go, Page } from "./main";
import { type Key, lang, showAccount, t, useBot, useStore } from "./store";
import { useInMatch } from "./Party";
import { isSeason, Logo, Mark, Pick } from "./ui";

export const PAGES: [Page, Key][] = [["start", "nav_start"], ["matches", "nav_matches"], ["skins", "nav_skins"], ["settings", "nav_settings"]];

/** The bot is at work, but there is no match to look at. */
const WORK = ["starting", "recovering", "lobby", "searching"];

export function Head({ page, go, id = "nav" }: { page: Page; go: Go; id?: string }) {
  const { s } = useStore(), b = useBot(), set = s!.settings, setup = s!.setup, match = useInMatch(b);
  return (
    <header className="pointer-events-none absolute inset-x-0 top-0 z-20 flex h-24 items-center justify-between px-[6vw] font-semibold">
      <div data-tauri-drag-region className="pointer-events-auto absolute inset-0" />
      <div className="relative flex min-w-0 items-center gap-8">
        <span className="shrink-0 text-[52px]"><Logo xmas={set.season && isSeason()} at={PAGES.findIndex(([p]) => p === page)} lead={id === "nav"} beat={WORK.includes(b.phase) && !match} full={page === "start"} busy={setup.on && (!setup.need || setup.need === "yes")} /></span>
        {!setup.on && s!.bots.length > 1 && <div className="pointer-events-auto min-w-0"><Pick left label={t("set_accounts")} value={b.id} onPick={showAccount} options={s!.bots.map((x, i) => [x.id, x.name || t("account_n", { n: i + 1 })] as const)} /></div>}
      </div>
      {!setup.on && <nav className="pointer-events-auto relative ml-6 flex shrink-0 gap-9">
        {PAGES.map(([p, k], i) => <button key={p} type="button" aria-current={p === page ? "page" : undefined} onClick={() => go(p)} title={`${t("key_ctrl")} + ${i + 1}`} className={cn("relative rounded-md", p === page ? "text-foreground" : "text-soft hover:text-foreground")}>{t(k)}{p === page && <Mark id={id} />}</button>)}
      </nav>}
    </header>
  );
}
