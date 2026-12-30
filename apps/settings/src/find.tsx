import { type RefObject, useEffect, useState } from "react";
import type { SectionId } from "./icons";
import type { Texts } from "./i18n";

/** Texts that name something on a page; lists of names are not among them. */
type Name = { [K in keyof Texts]: Texts[K] extends string ? K : never }[keyof Texts];

/** Every setting by its name, on the page that has it (see tests/find.test.mjs). */
export const NAMES: Record<SectionId, readonly Name[]> = {
  home: ["homeWinKey"],
  appearance: [
    "theme", "menuBarThemeSame", "menuBarTheme", "menuBarWindowTint", "wallpaperLiving", "wallpaperGalleryTitle",
    "wallpaperAutomatic", "wallpaperInterval", "ownWallpapers",
  ],
  dock: [
    "dockPosition", "dockPositionByDisplay", "dockMonitor", "dockApps", "startOnPointerDisplay", "dockEdgeGap", "size",
    "dockDensity", "iconStyle", "iconTint", "iconTileScale", "iconTileColors", "explorerIcon", "startIcon",
    "magnification", "magnifiedSize", "dockHidingMode", "dockWindowGap", "dockAutoHideSpeed", "windowSwitcher",
    "desktopMenu", "bounceOnOpen", "dockShimmer", "mascot", "mascotCharacter", "mascotAlwaysVisible", "mascotBreak",
    "showIndicators", "showRecents", "separatePinned", "jumpLists", "dockCards", "dockClock", "weatherShow",
    "weatherLocation", "weatherTemperatureUnit", "weatherStyle", "weatherCompact", "weatherCity", "dockMusic",
    "menuBarLocalMusic", "menuBarMusicFolder", "dockUsage", "dockSystemMonitor", "dockShelf", "dockQuote", "dockStatus",
    "dockItems", "showStart", "pinExplorer", "showDownloads", "showTrash", "shortcutsFolder",
  ],
  windows: ["genie", "genieSpeed", "showMinimized", "windowPreviews", "clickShowsWindows", "showOtherWorkspaces"],
  menubar: [
    "menuBarShow", "menuBarHidingMode", "menuBarContent", "menuBarMusic", "aiUsage", "accessoryBattery",
    "menuBarSystemMonitor", "menuBarNotifications", "menuBarAllDisplays", "menuBarDimInactive", "clockTarget",
    "menuBarIconSize", "menuBarIconSpacing", "menuBarClockFormat", "menuBarClockSize", "menuBarCircle",
    "menuBarIconStyle", "menuBarIconFile", "menuBarCircleMenu", "menuBarCircleExtraActions", "quotesShow",
  ],
  island: [
    "islandShow", "islandPosition", "menuBarIslandAiNotices", "menuBarShelf", "menuBarUsageSeparate",
    "menuBarUsagePosition", "islandHoverExpand", "musicVisualizer", "islandStyle", "menuBarIslandMerged",
    "menuBarIslandCoverTint", "menuBarIslandDarkPopups", "menuBarPlayerStyle", "menuBarUsageGrouping",
    "menuBarUsageGauge", "menuBarUsagePercent", "menuBarUsageWeekly", "menuBarUsageManualSpacing",
    "menuBarUsageSpacing", "menuBarUsageInnerSpacing",
  ],
  buddy: [
    "buddy", "buddyWeight", "buddyConnect", "buddyChat", "buddyHelps", "buddyFocusGuard", "buddyCleanLinks",
    "buddyWelcomeBack",
  ],
  search: [
    "searchEnabled", "searchStyle", "searchBlur", "searchBackgroundDim", "searchShortcut", "searchMonitor",
    "searchTheme", "searchOpacity", "searchCorners", "searchWidth", "searchPosition", "searchRows",
    "searchGroupResults", "searchContentResults", "searchHistory", "searchGroupFiles", "searchRefresh",
    "searchRebuild", "searchGroupWeb", "searchEngine", "searchCustomAddress",
  ],
  system: ["autostart", "performance", "keepFast", "language", "checkUpdates", "diagnostics", "importSettings", "reset"],
};

const plain = (text: string) =>
  text.toLocaleLowerCase().normalize("NFD").replace(/[\u0300-\u036f'’‘ʻʼ`]/g, "");

export interface Found { section: SectionId; name: string }

/** Settings whose name holds every word typed, those that start with it first. */
export function findSettings(t: Texts, typed: string): Found[] {
  const words = plain(typed).split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  const found: (Found & { rank: number })[] = [];
  for (const section of Object.keys(NAMES) as SectionId[]) {
    for (const key of NAMES[section]) {
      const name = plain(t[key]);
      if (words.every((word) => name.includes(word))) {
        found.push({ section, name: t[key], rank: name.startsWith(words[0]) ? 0 : 1 });
      }
    }
  }
  return found.sort((a, b) => a.rank - b.rank).map(({ section, name }) => ({ section, name }));
}

/** Scrolls to the setting of that name and lights it up for a moment. */
export function showSetting(page: HTMLElement, name: string) {
  const labels = page.querySelectorAll<HTMLElement>(".row-label, .visual-legend, .feature-name, .card-title");
  let row = [...labels].find((label) => label.textContent === name)
    ?.closest<HTMLElement>(".row-sub, .row, .visual-setting, .feature-tile, .card-group") ?? null;
  // One that is folded away belongs to the switch above it.
  while (row?.closest("[inert]")) row = row.closest("[inert]")!.previousElementSibling as HTMLElement | null;
  if (!row) return;
  row.scrollIntoView({ block: "center" });
  row.classList.remove("found");
  void row.offsetWidth;
  row.classList.add("found");
  row.querySelector<HTMLElement>("button, input, select")?.focus({ preventScroll: true });
}

/** The groups of a long page, read from its headings. */
export function Jumps({ page }: { page: RefObject<HTMLDivElement | null> }) {
  const [titles, setTitles] = useState<string[]>([]);
  const [current, setCurrent] = useState(0);
  const groups = () => [...page.current?.querySelectorAll<HTMLElement>(":scope > .card-group") ?? []];
  useEffect(() => {
    const body = page.current;
    if (!body) return;
    const read = () => {
      const next = groups().map((group) => group.querySelector(".card-title")?.textContent ?? "");
      setTitles((old) => old.join("\n") === next.join("\n") ? old : next);
    };
    const scrolled = () => {
      const edge = body.getBoundingClientRect().top + 40;
      const passed = groups().filter((group) => group.getBoundingClientRect().top <= edge).length;
      setCurrent(body.scrollTop + body.clientHeight >= body.scrollHeight - 2 && body.scrollTop > 0
        ? groups().length - 1 : Math.max(0, passed - 1));
    };
    read();
    scrolled();
    const watch = new MutationObserver(read);
    watch.observe(body, { childList: true });
    body.addEventListener("scroll", scrolled, { passive: true });
    return () => {
      watch.disconnect();
      body.removeEventListener("scroll", scrolled);
    };
  }, [page]);
  if (titles.length < 3) return null;
  return (
    <div className="jumps">
      {titles.map((title, index) => (
        <button
          type="button"
          key={title}
          className="jump"
          aria-current={index === current || undefined}
          onClick={() => page.current?.scrollTo({
            top: page.current.scrollTop + groups()[index].getBoundingClientRect().top - page.current.getBoundingClientRect().top - 4,
            behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth",
          })}
        >
          {title}
        </button>
      ))}
    </div>
  );
}
