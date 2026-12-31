import type { SectionId } from "./icons";
import type { Texts } from "./i18n";

/** Texts that name something on a page; lists of names are not among them. */
type Name = { [K in keyof Texts]: Texts[K] extends string ? K : never }[keyof Texts];

/** Every setting by its name, on the page that has it (see tests/find.test.mjs). */
export const NAMES: Record<SectionId, readonly Name[]> = {
  home: ["homeWinKey"],
  appearance: [
    "theme", "menuBarThemeSame", "menuBarTheme", "menuBarWindowTint", "wallpaperLiving", "glassFolders", "wallpaperGalleryTitle",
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
  windows: ["quickLook", "genie", "genieSpeed", "showMinimized", "windowPreviews", "clickShowsWindows", "showOtherWorkspaces"],
  menubar: [
    "menuBarShow", "menuBarHidingMode", "menuBarContent", "menuBarSigns", "menuBarMusic", "aiUsage", "accessoryBattery",
    "menuBarSystemMonitor", "menuBarNotifications", "menuBarAllDisplays", "menuBarDimInactive", "clockTarget",
    "menuBarIconSize", "menuBarIconSpacing", "menuBarClockFormat", "menuBarClockSize", "menuBarCircle",
    "menuBarIconStyle", "menuBarIconFile", "menuBarCircleMenu", "menuBarCircleExtraActions", "quotesShow",
  ],
  island: [
    "islandShow", "islandPosition", "menuBarIslandAiNotices", "menuBarShelf", "menuBarUsageSeparate",
    "menuBarUsagePosition", "islandHoverExpand", "islandNews", "musicVisualizer", "islandStyle", "menuBarIslandMerged",
    "menuBarIslandCoverTint", "menuBarIslandDarkPopups", "menuBarPlayerStyle", "menuBarUsageGrouping",
    "menuBarUsageGauge", "menuBarUsagePercent", "menuBarUsageWeekly", "menuBarUsageManualSpacing",
    "menuBarUsageSpacing", "menuBarUsageInnerSpacing",
  ],
  care: ["careMode", "careEvery", "careNight", "careApps", "careLeaving", "careReopen"],
  ai: ["chatConnect", "buddyHands", "aiOther", "buddyApiService", "buddyApiKey", "buddyApiModel"],
  buddy: [
    "buddy", "buddyWeight", "buddyConnect", "buddyHelps", "buddyFocusGuard", "buddyCleanLinks",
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
  const labels = page.querySelectorAll<HTMLElement>(".row-label, .visual-legend, .feature-name, .card-title, .fold-title");
  let row = [...labels].find((label) => label.textContent === name)
    ?.closest<HTMLElement>(".row-sub, .row, .visual-setting, .feature-tile, .card-group, .fold") ?? null;
  // One that is folded away belongs to the switch above it.
  while (row?.closest(".row-sub[inert]")) row = row.closest(".row-sub[inert]")!.previousElementSibling as HTMLElement | null;
  if (!row) return;
  const shown = row;
  openFolds(shown, () => {
    shown.scrollIntoView({ block: "center" });
    shown.classList.remove("found");
    void shown.offsetWidth;
    shown.classList.add("found");
    shown.querySelector<HTMLElement>(".row-control button, button:not(.why-button), input, select")?.focus({ preventScroll: true });
  });
}

/** Opens the closed group something is in, and goes on once it is there. */
export function openFolds(element: HTMLElement, then: () => void) {
  const fold = element.closest<HTMLElement>('.fold[data-open="false"]');
  if (!fold) return then();
  fold.querySelector<HTMLButtonElement>(".fold-head")?.click();
  // As long as it takes to unfold.
  window.setTimeout(then, 260);
}
