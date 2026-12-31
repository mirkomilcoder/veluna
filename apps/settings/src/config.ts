import { Channel, invoke } from "@tauri-apps/api/core";

export type Language =
  | "auto"
  | "es"
  | "en"
  | "fr"
  | "de"
  | "zh"
  | "zh-TW"
  | "hi"
  | "ar"
  | "bn"
  | "pt"
  | "ru"
  | "ko"
  | "fa"
  | "tr"
  | "uz";
export type IslandStyle = "notch" | "bubble";
export type PlayerStyle = "classic" | "card";
export type IslandPosition = "left" | "center" | "right";
/** One capsule for every AI, or one each. */
export type UsageGrouping = "together" | "capsules";
/** What the menu bar clock shows. */
export type ClockFormat = "full" | "day" | "time";
/** When the bar moves on to the next of the user's phrases. */
export type QuoteChange = "never" | "hourly" | "daily";
/** How a quota's percentage is drawn. */
export type UsageGauge = "classic" | "ring" | "border";
export type Performance = "auto" | "full" | "light";
export type GenieSpeed = "normal" | "fast" | "faster";
/** Which apps open their window previews while hovered. */
export type WindowPreviews = "always" | "multiple" | "never";
/** A card at the Dock's end, after the apps. */
export type DockWidget = "weather" | "clock" | "media" | "usage" | "monitor" | "shelf" | "quote" | "status";
export type MascotCharacter =
  | "crab"
  | "cat"
  | "fox"
  | "capybara"
  | "mochi"
  | "girl"
  | "santa";
export type DockPosition = "left" | "bottom" | "right";
export type DockApps = "all" | "display";
export type DockDensity = "compact" | "normal" | "spacious";
export type DockAutoHideSpeed = "smooth" | "normal" | "fast";
/** View of the existing two settings; saved atomically as a mutually exclusive pair. */
export type DockHidingMode = "visible" | "automatic" | "intelligent";
/** What icon tiles are made of. */
export type IconTileStyle = "glass" | "light" | "dark" | "tinted";
/** Icons as they are, or on tiles (`iconTiles`), on the Dock and Launchpad. */
export type IconStyle = "original" | IconTileStyle;
/** File Explorer on the Dock: Windows' icon or macOS's Finder. */
export type ExplorerIcon = "native" | "finder";
/** Start on the Dock: the logo on a blue tile, or the logo alone. */
export type StartIcon = "tile" | "logo";
/** `auto` follows Windows' light or dark mode. */
export type Appearance =
  | "auto"
  | "light"
  | "dark"
  | "frosted"
  | "clear"
  | "liquidGlass";
export interface WeatherLocation {
  latitudeE2: number;
  longitudeE2: number;
  updatedAt: number;
}
export interface LocatedWeather extends WeatherLocation {
  city?: WeatherCity | null;
}
export type WeatherLocationMode = "auto" | "city";
export type WeatherTemperatureUnit = "celsius" | "fahrenheit";
/** What the weather card is drawn on: its blue sky or the Dock's glass (#201). */
export type WeatherStyle = "sky" | "glass";
export interface WeatherCity { label: string; latitudeE2: number; longitudeE2: number; timezone?: string | null }

export type SearchMonitor = "mouse" | "active" | "primary";
export type SearchEngine = "google" | "bing" | "duckduckgo" | "brave" | "ecosia" | "startpage" | "custom";
export type Guardian = "off" | "on" | "full";

export type SearchStyle = "spotlight" | "launchpad" | "both";
export type SearchTheme = "dock" | "windows" | "light" | "dark";
export interface SearchKeyword {
  word: string;
  url: string;
}

/** Mirrors `veluna_config::SearchConfig`. */
export interface SearchConfig {
  enabled: boolean;
  hotkey: string;
  monitor: SearchMonitor;
  keepQuery: boolean;
  style: SearchStyle;
  launchBlur: boolean;
  launchDim: number;
  theme: SearchTheme;
  glass: boolean;
  opacity: number;
  corners: number;
  closeOnBlur: boolean;
  width: number;
  position: number;
  maxRows: number;
  compact: boolean;
  headers: boolean;
  showApps: boolean;
  showSystemSettings: boolean;
  showFolders: boolean;
  showFiles: boolean;
  showContents: boolean;
  showDefinitions: boolean;
  showCalculator: boolean;
  showAddresses: boolean;
  showWebSearch: boolean;
  contentResults: number;
  learn: boolean;
  standardFolders: Record<"desktop" | "documents" | "downloads" | "pictures" | "music" | "videos", boolean>;
  folders: string[];
  excludedFolders: string[];
  hiddenFiles: boolean;
  refreshMinutes: number;
  engine: SearchEngine;
  customSearch: string;
  keywordsEnabled: boolean;
  keywords: SearchKeyword[];
}

/** The ranges `veluna_config` keeps these settings within. */
export const SEARCH_LIMITS = {
  width: { min: 520, max: 960 },
  opacity: { min: 30, max: 95 },
  corners: { min: 0, max: 28 },
  position: { min: 0, max: 40 },
  maxRows: { min: 4, max: 12 },
  contentResults: { min: 1, max: 6 },
} as const;

/** Mirrors `veluna_config::MenuBarIcon`. */
export type MenuBarIcon = "ring" | "windows" | "custom";
/** Why a picture was refused: `veluna_shell::menu_icon::Problem` codes. */
export type IconProblem = "format" | "size" | "square" | "dimensions" | "save";

/** The two ways services are spoken to: Chat Completions or Messages. */
export type ApiFormat = "openai" | "anthropic";

/** Mirrors `veluna_config::Config`. */
/** The living wallpaper's colors, in the order of `wallpaperWorlds`. */
export const WALLPAPER_WORLDS = ["day", "dawn", "noon", "dusk", "evening", "night", "ocean", "emerald", "violet", "silver", "rest"] as const;
export type WallpaperWorld = (typeof WALLPAPER_WORLDS)[number];

export interface Config {
  version: number;
  pinned: string[];
  recent: string[];
  autoHide: boolean;
  smartHide: boolean;
  iconSize: number;
  magnification: boolean;
  magnifiedSize: number;
  dockPosition: DockPosition;
  /** Optional per-display dock edge overrides when `dockAllDisplays` is on. */
  dockPositionByDisplay?: Record<string, DockPosition>;
  dockMonitor: string | null;
  /** Show simultaneous Docks on every connected display at the same time. */
  dockAllDisplays?: boolean;
  dockApps?: DockApps;
  dockEdgeGap: number;
  /** Space between the dock and maximized windows; 0 lets them touch. */
  dockWindowGap?: number;
  dockDensity: DockDensity;
  /** Every app, folder and the Trash on the same rounded tile (#195). */
  iconTiles?: boolean;
  iconTileStyle?: IconTileStyle;
  explorerIcon?: ExplorerIcon;
  startIcon?: StartIcon;
  /** `#rrggbb` for tinted tiles; empty follows Windows' accent. */
  iconTint?: string;
  /** Tiles chosen by hand from an icon's menu: `#rrggbb`, or `none` to keep
   * that icon as it is. Keyed by the Dock item's id. */
  iconTileColors?: Record<string, string>;
  /** Percentage scale for enclosed squircle Dock icons outside Compact spacing (#236). */
  iconTileScale?: number;
  dockAutoHideSpeed: DockAutoHideSpeed;
  showStart: boolean;
  /** A tap of the Windows key opens Start on the display with the pointer. */
  startOnPointerDisplay?: boolean;
  showTrash: boolean;
  showDownloads: boolean;
  pinExplorer: boolean;
  genie: boolean;
  genieSpeed: GenieSpeed;
  /** How much of the PC the looks may use; missing in files of before 0.4. */
  performance?: Performance;
  /** What is in the way of the app in front steps back; missing before 0.4.3. */
  keepFast?: boolean;
  showMinimized: boolean;
  showOtherWorkspaces: boolean;
  windowPreviews: WindowPreviews;
  clickShowsWindows: boolean;
  jumpLists: boolean;
  menuBar: boolean;
  menuBarAutoHide: boolean;
  menuBarSmartHide?: boolean;
  aiUsage: boolean;
  menuBarMusic: boolean;
  /** Recent default-output levels beside the track title; enabled by default, without PCM capture. */
  menuBarMusicVisualizer?: boolean;
  /** Always keep the music island visible backed by the PC's local music library. */
  menuBarLocalMusic?: boolean;
  /** Optional custom folder for local music; null uses the Windows Music folder. */
  menuBarMusicFolder?: string | null;
  menuBarIslandStyle: IslandStyle;
  /** Veluna's own Alt+Tab and Win+Tab; off leaves them to Windows. */
  windowSwitcher?: boolean;
  desktopMenu?: boolean;
  /** Expand the music or AI usage island automatically on pointer hover. */
  menuBarIslandHoverExpand?: boolean;
  menuBarIslandNews?: boolean;
  /** Looks after pauses and sleep; "full" begins them itself. */
  guardian?: Guardian;
  guardianEvery?: number;
  /** Minutes since midnight; null for never. */
  guardianNight?: number | null;
  /** Minutes a day, by the app's id. */
  guardianLimits?: Record<string, number>;
  noticeLeaving?: boolean;
  reopen?: boolean;
  /** A bell at the right end of the menu bar that opens the notification center. */
  menuBarNotifications: boolean;
  menuBarExtras?: boolean;
  glassFolders?: boolean;
  quickLook?: boolean;
  /** What the clock opens (an app, shortcut or URI); null for the notification center. */
  menuBarClockTarget: string | null;
  accessoryBattery: boolean;
  weather?: boolean;
  /** A shorter weather card: the degrees and the sky only (issue #198). */
  weatherCompact?: boolean;
  weatherStyle?: WeatherStyle;
  /** The time and date in the Dock, beside the weather (issue #159). */
  dockClock?: boolean;
  /** A Now Playing media card in the Dock (issue #314). */
  dockMusic?: boolean;
  dockUsage?: boolean;
  /** Live system monitor card (CPU, RAM, network speed) in the Dock (issue #314). */
  dockSystemMonitor?: boolean;
  /** Compact system status controls card in the Dock (issue #314). */
  dockStatus?: boolean;
  /** A card that keeps copies of the files dropped on it (issue #314). */
  dockShelf?: boolean;
  /** One of the user's own phrases as a card. */
  dockQuote?: boolean;
  /** The cards' order, as dragged in the Dock. */
  dockWidgetOrder?: string[];
  weatherTemperatureUnit?: WeatherTemperatureUnit;
  weatherLocation?: WeatherLocation | null;
  weatherAutoCity?: WeatherCity | null;
  weatherLocationMode?: WeatherLocationMode;
  weatherCity?: WeatherCity | null;
  menuBarSystemMonitor?: boolean;
  /** The menu bar on every display, not only the primary one. */
  menuBarAllDisplays?: boolean;
  /** As on macOS, the bar of a display not in use dims. */
  menuBarDimInactive?: boolean;
  /** An always visible bar takes the maximized window's colour. */
  menuBarWindowTint?: boolean;
  /** Whether the island shows in the menu bar. */
  menuBarIsland?: boolean;
  /** Where the island sits; "auto" keeps each style's own place. */
  menuBarIslandPosition?: IslandPosition | "auto";
  /** The AI usage leaves the island for capsules of its own. */
  menuBarUsageSeparate?: boolean;
  /** Where the separate AI usage sits; "auto" is the right. */
  menuBarUsagePosition?: IslandPosition | "auto";
  menuBarUsageGrouping?: UsageGrouping;
  /** "border" needs a capsule per AI; elsewhere it reads as "classic". */
  menuBarUsageGauge?: UsageGauge;
  /** The weekly AI limit beside the current one in the bar. */
  menuBarUsageWeekly?: boolean;
  /** Percentages beside each AI in the bar; off, only the logos. */
  menuBarUsagePercent?: boolean;
  /** Size of the items on the right of the menu bar (icon font size). */
  menuBarIconSize?: number;
  menuBarIconSpacing?: number;
  menuBarClockFormat?: ClockFormat;
  menuBarClockSize?: number;
  /** One of the user's own phrases beside the bar's status icons. */
  menuBarQuote?: boolean;
  /** The phrases, for the bar and the Dock's card. */
  quotes?: string[];
  quoteChange?: QuoteChange;
  /** The two AI spacings below apply; off, the bar keeps its own. */
  menuBarUsageManualSpacing?: boolean;
  /** Pixels between one AI and the next. */
  menuBarUsageSpacing?: number;
  /** Pixels between the circle (or the logo) and the percentage. */
  menuBarUsageInnerSpacing?: number;
  /** The player's popup; "classic" unless chosen. */
  menuBarPlayerStyle?: PlayerStyle;
  /** The notch grows as one piece with its panel; off by default. */
  menuBarIslandMerged?: boolean;
  menuBarIslandCoverTint?: boolean;
  /** Media and AI usage popups use the island's deep dark surface; on by default. */
  menuBarIslandDarkPopups?: boolean;
  /** Claude Code notices in the bar; off by default, installs its hooks. */
  menuBarIslandAiNotices?: boolean;
  /** Files dropped on the island are kept as copies to drag elsewhere; off by default. */
  menuBarShelf?: boolean;
  showIndicators: boolean;
  showRecents: boolean;
  /** A divider between pinned apps and running apps that are not pinned. */
  separatePinned?: boolean;
  bounceOnOpen: boolean;
  /** The soft highlight that sweeps across the Dock's glass. */
  dockShimmer?: boolean;
  /** The mascot on the Dock. Off by default. */
  companion?: boolean;
  mascotCharacter?: MascotCharacter;
  mascotAlwaysVisible?: boolean;
  mascotBreakReminder?: boolean;
  /** The AI that answers in the chat, by its address. */
  buddyApiFormat?: ApiFormat;
  buddyApiUrl?: string;
  buddyApiModel?: string;
  buddyApiHands?: boolean;
  checkUpdates: boolean;
  /** Veluna's AI is on: it listens and answers. */
  voiceOn?: boolean;
  /** Called by its name, it answers its owner's voice only. */
  voiceOwner?: boolean;
  /** It listens for "Hey Veluna". */
  voiceWake?: boolean;
  voiceStrong?: boolean;
  /** What is said goes to Google to be written down. */
  voiceCloud?: boolean;
  /** It goes on listening after an answer. */
  voiceFollow?: boolean;
  /** Each call begins a chat of its own. */
  voiceNewChat?: boolean;
  /** Veluna's silk and glass mark move behind the desktop icons. */
  liveWallpaper?: boolean;
  liveWallpaperWorld?: WallpaperWorld;
  language: Language;
  appearance: Appearance;
  /** The menu bar's own theme; null (or missing) gives it the dock's. */
  menuBarAppearance: Appearance | null;
  /** The folder shown at the right of the dock, whose contents open as a menu. */
  shortcutsFolder: string | null;
  search: SearchConfig;
  menuBarCircle?: boolean;
  menuBarCircleMenu?: boolean;
  menuBarCircleExtraActions?: boolean;
  menuBarIcon?: MenuBarIcon;
  menuBarIconFile?: string | null;
}

export const ICON_SIZE = { min: 24, max: 96 } as const;
export const ICON_TILE_SCALE = { min: 75, max: 125, default: 100 } as const;
export const DOCK_EDGE_GAP = { min: 0, max: 32 } as const;
export const DOCK_WINDOW_GAP = { min: 0, max: 32 } as const;
export const USAGE_SPACING = { min: 0, max: 48 } as const;
export const USAGE_INNER_SPACING = { min: 0, max: 24 } as const;
export const MAX_MAGNIFIED_SIZE = 160;

export const loadConfig = () => invoke<Config>("get_config");
/** A `.catch` handler for failures the window recovers from on its own:
 * nothing is shown, but the error is written to veluna.log. */
export const logError = (context: string) => (error: unknown) => {
  void invoke<void>("log_frontend_error", { context, message: String(error) }).catch(() => { });
};
export const takeSettingsTarget = () =>
  invoke<"weather" | null>("settings_target");
export const defaultConfig = () => invoke<Config>("default_config");
export const saveConfig = (patch: Partial<Config>, previewMascot = false) =>
  invoke<Config>("set_config", { patch, previewMascot });
export const getAutostart = () => invoke<boolean>("get_autostart");
/** Current Windows values for display only; never merge these into Config. */
export interface WindowsPreferences {
  animations: boolean;
  displays: {
    id: string;
    name: string;
    width: number;
    height: number;
    primary: boolean;
  }[];
}

let windowsPreferencesRequest: Promise<WindowsPreferences> | undefined;
/** Coalesce overlapping focus/StrictMode reads, but reread after returning from Windows Settings. */
export const loadWindowsPreferences = () =>
  windowsPreferencesRequest ??= invoke<WindowsPreferences>(
    "windows_preferences",
  )
    .finally(() => {
      windowsPreferencesRequest = undefined;
    });
export const openAnimationSettings = () =>
  invoke<void>("open_animation_settings");
export const setAutostart = (enabled: boolean) =>
  invoke<void>("set_autostart", { enabled });
/** The folder the user picks, or null if they cancel. */
export const pickFolder = (current: string | null) =>
  invoke<string | null>("pick_folder", { current });
/** An app or shortcut for the clock to open, or null if the user cancels. */
export const pickClockTarget = (
  current: string | null,
  apps: string,
  all: string,
) => invoke<string | null>("pick_clock_target", { current, apps, all });
/** The kept copy of the picture chosen; null if the user cancels. */
export const pickMenuIcon = (current: string | null, images: string) =>
  invoke<string | null>("pick_menu_icon", { current, images });
export const menuIconPreview = (path: string) => invoke<string | null>("menu_icon_preview", { path });
/** Version, Windows build, displays and settings without location or user name. */
/** Google's page where a free key is made, and connecting with it. */
export const chatFreeKey = () => invoke<void>("chat_free_key");
export const chatConnect = (key: string) => invoke<void>("chat_connect", { key });
/** The island says a kind word now, to see what it is like. */
export const careTry = () => invoke<void>("care_try");
/** Mirrors `VoiceState` of src-tauri/src/voice.rs. */
export interface VoiceState {
  light: boolean;
  strong: boolean;
  /** It knows how its owner calls it. */
  taught: boolean;
  /** How much of each is here, 0 to 1, while it is not whole. */
  lightPart: number;
  strongPart: number;
}
export const voiceState = () => invoke<VoiceState>("voice_state");
/** Asks the island to do it. */
export const voiceDo = (what: "fetch" | "fetchStrong" | "teach" | "listen" | "setup") => invoke<void>("voice_do", { what });

/** Mirrors `Day` of crates/veluna-shell/src/activity.rs. */
export interface ActivityDay {
  day: number;
  minutes: number;
  night: number;
  pauses: number;
  apps: Record<string, { name: string; minutes: number }>;
}
export const activityDays = () => invoke<ActivityDay[]>("activity_days");
export const activityForget = () => invoke<void>("activity_forget");
/** Windows Hello; null when this PC has none. */
export const askWho = (reason: string) => invoke<boolean | null>("ask_who", { reason });

export const diagnostics = () => invoke<string>("diagnostics");
/** Applies a pasted report or config.json; pinned and recent apps stay. */
export const importSettings = (text: string) => invoke<Config>("import_settings", { text });
export const locateWeather = (language: string) =>
  invoke<LocatedWeather>("locate_weather", { language });
export const searchWeatherCities = (query: string, language: string) =>
  invoke<WeatherCity[]>("search_weather_cities", { query, language });
export const cancelWeatherLocation = () =>
  invoke<void>("cancel_weather_location");
export const openWeatherLocationSettings = () =>
  invoke<void>("open_weather_location_settings");
export const openWeatherAttribution = () =>
  invoke<void>("open_weather_attribution");
let wallpaperRequest: Promise<string | null> | undefined;
/** Share overlapping reads, but let a later focus retry a missing/changed image. */
export const loadWallpaperPreview = () => {
  if (!wallpaperRequest) {
    const request = invoke<string | null>("wallpaper_preview").catch(() => null)
      .finally(() => {
        if (wallpaperRequest === request) wallpaperRequest = undefined;
      });
    wallpaperRequest = request;
  }
  return wallpaperRequest;
};
let wallpaperSelectionRequest: Promise<number | null> | undefined;
/** Share overlapping reads from StrictMode or quick section navigation. */
export const loadWallpaperSelection = () => {
  if (wallpaperSelectionRequest) return wallpaperSelectionRequest;
  const request = invoke<number | null>("wallpaper_selection").finally(() => {
    if (wallpaperSelectionRequest === request) {
      wallpaperSelectionRequest = undefined;
    }
  });
  wallpaperSelectionRequest = request;
  return request;
};
export const applyWallpaper = async (id: number) => {
  await invoke<void>("apply_wallpaper", { id });
  wallpaperRequest = undefined;
  wallpaperSelectionRequest = undefined;
};

/** The user's own pictures, by file name, from the Veluna folder in Pictures. */
export const loadOwnWallpapers = () => invoke<string[]>("own_wallpapers");
export const loadOwnWallpaperPreview = (name: string) => invoke<string | null>("own_wallpaper_preview", { name });
export const loadOwnWallpaperSelection = () => invoke<string | null>("own_wallpaper_selection");
/** `images` names the dialog's file type; null when the user cancels. */
export const addOwnWallpaper = (images: string) => invoke<string | null>("add_own_wallpaper", { images });
export const applyOwnWallpaper = async (name: string) => {
  await invoke<void>("apply_own_wallpaper", { name });
  wallpaperRequest = undefined;
  wallpaperSelectionRequest = undefined;
};

export interface WallpaperSlideshow { enabled: boolean; intervalMinutes: number }
export interface WallpaperProgress { completed: number; total: number }
export const loadWallpaperSlideshow = () => invoke<WallpaperSlideshow>("wallpaper_slideshow");
export const setWallpaperSlideshow = async (enabled: boolean, intervalMinutes: number, onProgress?: (progress: WallpaperProgress) => void) => {
  const progress = new Channel<WallpaperProgress>();
  if (onProgress) progress.onmessage = onProgress;
  const state = await invoke<WallpaperSlideshow>("set_wallpaper_slideshow", { enabled, intervalMinutes, progress });
  wallpaperRequest = undefined;
  wallpaperSelectionRequest = undefined;
  return state;
};

export interface UpdateStatus {
  /** What the dock's last look came to; null before the first one. */
  state: "looking" | "newest" | "ready" | "failed" | null;
  version: string;
  /** Unix seconds; 0 if never. */
  checkedAt: number;
}
export const updateStatus = () => invoke<UpdateStatus>("update_status");
/** Has the dock look for an update, or install the one that is ready. */
export const askUpdate = (install: boolean) => invoke<void>("ask_update", { install });

export interface SearchStatus {
  running: boolean;
  /** The shortcut in effect; null if none could be claimed. */
  hotkey: string | null;
  /** Whether definitions have a dictionary to come from. */
  dictionary: boolean;
}
export const loadSearchStatus = () => invoke<SearchStatus>("search_status");
/** Releases the search shortcut while a new one is typed, then claims it again. */
export const suspendSearchHotkey = (suspend: boolean) => invoke<void>("suspend_search_hotkey", { suspend });
export const rebuildSearchIndex = () => invoke<void>("rebuild_search_index");
export const clearSearchHistory = () => invoke<void>("clear_search_history");
/** The section Settings was started to show, if any. */
export const initialSection = () => invoke<string | null>("initial_section");

/** Whether Claude Code and Codex are on this PC. */
export const chatPrograms = () => invoke<[claude: boolean, codex: boolean]>("chat_programs");
/** Kept encrypted by Windows, for the address in the settings; empty forgets it. */
export const setChatKey = (key: string) => invoke<void>("set_chat_key", { key });
export const hasChatKey = () => invoke<boolean>("has_chat_key");
export const chatModels = () => invoke<string[]>("chat_models");
