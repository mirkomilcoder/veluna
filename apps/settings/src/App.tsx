import { getVersion } from "@tauri-apps/api/app";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { type CSSProperties, useCallback, useEffect, useRef, useState } from "react";
import {
  type Appearance,
  type Config,
  type DockPosition,
  type DockDensity,
  type DockApps,
  type DockAutoHideSpeed,
  type DockHidingMode,
  type IconStyle,
  type ExplorerIcon,
  type StartIcon,
  type GenieSpeed,
  type Performance,
  type MascotCharacter,
  type IslandStyle, type IslandPosition, type PlayerStyle,
  type UsageGrouping, type UsageGauge, type ClockFormat,
  type Language,
  type WindowsPreferences,
  type WindowPreviews,
  ICON_SIZE,
  ICON_TILE_SCALE,
  DOCK_EDGE_GAP,
  DOCK_WINDOW_GAP,
  USAGE_SPACING,
  USAGE_INNER_SPACING,
  MAX_MAGNIFIED_SIZE,
  type IconProblem,
  type MenuBarIcon,
  menuIconPreview,
  pickMenuIcon,
  defaultConfig,
  getAutostart,
  initialSection,
  openAnimationSettings,
  loadWindowsPreferences,
  loadConfig,
  loadWallpaperPreview,
  logError,
  takeSettingsTarget,
  diagnostics,
  importSettings,
  pickClockTarget,
  pickFolder,
  saveConfig,
  setAutostart,
} from "./config";
import { Card, Fold, FeatureTile, FeatureTiles, Row, Segmented, Select, Slider, SubRow, Toggle, VisualChoices } from "./controls";
import {
  AccessoriesTilePreview, DisplaysTilePreview, DockCardsPreview, DockDensityPreview, DockIconPreview, DockItemPreview, DockPreview, HidingPreview, HoverPreview,
  IslandPreview, MascotPreview, MenuIconPreview, MonitorTilePreview, MusicTilePreview, MusicVisualizerPreview, NotificationsTilePreview, PlayerStylePreview, SettingIcon,
  SpeedPreview, ThemePreview, UsageGaugePreview, UsageTilePreview, IconStylePreview, TintSwatches,
} from "./visuals";
import { type Found, findSettings, openFolds, showSetting } from "./find";
import { type SectionId, SectionIcon } from "./icons";
import { AiSection } from "./AiSection";
import { Chat } from "./chat/Chat";
import { CareSection } from "./CareSection";
import { SearchSection } from "./SearchSection";
import { HomeSection } from "./HomeSection";
import { Stage } from "./Stage";
import { LivingWallpapers, STILLS } from "./LivingWallpapers";
import { WallpaperGallery } from "./WallpaperGallery";
import { OwnWallpapers } from "./OwnWallpapers";
import { DockQuoteRows, QuotesCard } from "./QuotesCard";
import { UpdateRow, UpdateTile } from "./Updates";
import { WeatherSettings } from "./WeatherSettings";
import veluna from "./assets/veluna.png";
import { type Texts, LANGUAGE_OPTIONS, resolveLanguage, textsFor } from "./i18n";

/** Coalesce input without postponing the preview until a slider stops moving. */
const SAVE_INTERVAL_MS = 32;
/** How long the reset button stays armed after the first click. */
const RESET_CONFIRM_MS = 4000;

export function App() {
  const [config, setConfig] = useState<Config | null>(null);
  const [autostart, setAutostartState] = useState(false);
  const [windowsPreferences, setWindowsPreferences] = useState<WindowsPreferences | null>(null);
  // Keep the animation notice from flashing while the initial system read is pending.
  const animations = windowsPreferences?.animations ?? true;
  const [section, setSection] = useState<SectionId>("home");
  /** The chat is a page inside the AI's own. */
  const [chatting, setChatting] = useState(false);
  const closeChat = useCallback(() => setChatting(false), []);
  const [weatherTarget, setWeatherTarget] = useState(0);
  const [quotesTarget, setQuotesTarget] = useState(false);
  const [typed, setTyped] = useState("");
  const [found, setFound] = useState<Found | null>(null);
  const page = useRef<HTMLDivElement>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [version, setVersion] = useState("");
  const [confirmingReset, setConfirmingReset] = useState(false);
  const [diagnosticsState, setDiagnosticsState] = useState<"" | "copied" | "error">("");
  const [importOpen, setImportOpen] = useState(false);
  const [importText, setImportText] = useState("");
  const [importState, setImportState] = useState<"" | "done" | "empty" | "invalid" | "error">("");
  const [wallpaper, setWallpaper] = useState<string | null>(null);
  const [wallpaperChanges, setWallpaperChanges] = useState(0);
  const wallpaperRevision = useRef(0);
  const pending = useRef<Partial<Config> | null>(null);
  const pendingMascotPreview = useRef(false);
  const writes = useRef(Promise.resolve(true));
  const timer = useRef<number | undefined>(undefined);
  const resetTimer = useRef<number | undefined>(undefined);

  const flushSettings = useCallback(() => {
    window.clearTimeout(timer.current);
    timer.current = undefined;
    if (pending.current) {
      writes.current = writes.current.then(async () => {
        // Take the patch when its turn starts. A failed earlier write can then
        // rejoin the queue without overwriting a newer choice for the same key.
        const latest = pending.current;
        if (!latest) return true;
        pending.current = null;
        const previewMascot = pendingMascotPreview.current;
        pendingMascotPreview.current = false;
        try {
          await saveConfig(latest, previewMascot);
          setFailed(null);
          return true;
        } catch (error) {
          const newerMascotChoice = pending.current && "mascotCharacter" in pending.current;
          pending.current = Object.assign({}, latest, pending.current);
          if (!newerMascotChoice) pendingMascotPreview.current ||= previewMascot;
          setFailed(String(error));
          return false;
        }
      });
    }
    return writes.current;
  }, []);

  /** After something else wrote the settings. */
  const reloadConfig = useCallback(async () => {
    await flushSettings();
    setConfig(await loadConfig());
  }, [flushSettings]);

  useEffect(() => {
    let alive = true;
    let focusRead = 0;
    const readWindowsPreferences = () => {
      loadWindowsPreferences()
        .then((values) => { if (alive) setWindowsPreferences(values); })
        .catch(logError("Windows preferences"));
    };
    const refreshOnFocus = async () => {
      const read = ++focusRead;
      readWindowsPreferences();
      const queued = flushSettings();
      if (!await queued || !alive || pending.current || writes.current !== queued) return;
      const loaded = await loadConfig();
      // A dock menu may have hidden an item. Never replace a newer local edit
      // or a newer focus read with an older snapshot from the native bridge.
      if (alive && read === focusRead && !pending.current && writes.current === queued) {
        setConfig(loaded);
      }
    };
    const refreshWallpaper = () => {
      const read = ++wallpaperRevision.current;
      loadWallpaperPreview().then((image) => {
        if (alive && read === wallpaperRevision.current) setWallpaper(image);
      });
    };
    const onFocus = () => { refreshWallpaper(); readTarget(); void refreshOnFocus().catch(logError("refresh on focus")); };
    readWindowsPreferences();
    refreshWallpaper();
    window.addEventListener("focus", onFocus);
    Promise.all([loadConfig(), getAutostart()])
      .then(([loaded, starts]) => {
        if (!alive) return;
        setConfig(loaded);
        setAutostartState(starts);
      })
      .catch((error) => alive && setFailed(String(error)));
    // The search window's "settings" result opens this app at its page, and
    // the island's menu at the Island page. The phrases' menus open the menu
    // bar or the Dock page, at the phrases.
    const openSection = (wanted: string | null) => {
      if (!alive) return;
      if (wanted === "search" || wanted === "island" || wanted === "ai") setSection(wanted);
      if (wanted === "chat") setSection("ai");
      setChatting(wanted === "chat");
      if (wanted === "menubar" || wanted === "dock") {
        setSection(wanted);
        setQuotesTarget(true);
      }
    };
    initialSection().then(openSection).catch(() => { });
    const shown = listen<string>("show-section", ({ payload }) => openSection(payload));
    getVersion()
      .then((current) => alive && setVersion(current))
      .catch(logError("version"));
    const readTarget = () => {
      void takeSettingsTarget().then((target) => {
        if (alive && target === "weather") {
          setSection("dock");
          setWeatherTarget((current) => current + 1);
        }
      }).catch(logError("settings target"));
    };
    // Subscribe before consuming the initial target; the native one-shot state
    // retains requests made before this webview finished loading.
    const navigation = listen("settings-navigation", readTarget).then((unlisten) => {
      if (alive) readTarget();
      return unlisten;
    }).catch(() => {
      if (alive) readTarget();
      return () => { };
    });
    let closing = false;
    const close = getCurrentWindow().onCloseRequested(async (event) => {
      if (!alive || closing) {
        event.preventDefault();
        return;
      }
      closing = true;
      // A change can be buffered or queued while an earlier write finishes.
      let drained: Promise<boolean>;
      do {
        drained = flushSettings();
        if (!await drained) {
          event.preventDefault();
          closing = false;
          return;
        }
      } while (pending.current || writes.current !== drained);
    });
    return () => {
      alive = false;
      window.removeEventListener("focus", onFocus);
      window.clearTimeout(timer.current);
      window.clearTimeout(resetTimer.current);
      shown.then((unlisten) => unlisten()).catch(() => { });
      navigation.then((unlisten) => unlisten()).catch(() => { });
      close.then((unlisten) => unlisten()).catch(() => { });
    };
  }, [flushSettings]);

  useEffect(() => {
    if (!config || !quotesTarget) return;
    const quotes = document.getElementById("quotes-settings");
    if (quotes) openFolds(quotes, () => quotes.scrollIntoView({ block: "center" }));
    setQuotesTarget(false);
  }, [config, section, quotesTarget]);

  useEffect(() => {
    if (config && section === "dock" && weatherTarget) {
      const target = document.getElementById("weather-settings");
      if (target) {
        openFolds(target, () => target.scrollIntoView({ block: "start" }));
        setWeatherTarget(0);
      }
    }
  }, [!!config, section, weatherTarget]);

  // The page of a found setting has to be there before it can be shown.
  useEffect(() => {
    if (!found || !page.current) return;
    showSetting(page.current, found.name);
    setFound(null);
  }, [found]);

  // Shows the change at once and saves the latest value shortly after, so a
  // slider drag does not write the file on every pixel.
  const update = useCallback((patch: Partial<Config>, previewMascot = false) => {
    setConfig((current) => {
      if (!current) return current;
      const next = { ...current, ...patch };
      if (next.magnifiedSize < next.iconSize) next.magnifiedSize = next.iconSize;
      return next;
    });
    pending.current = { ...pending.current, ...patch };
    if ("mascotCharacter" in patch) pendingMascotPreview.current = previewMascot;
    if (timer.current === undefined) {
      timer.current = window.setTimeout(() => void flushSettings(), SAVE_INTERVAL_MS);
    }
  }, [flushSettings]);

  const changeAutostart = useCallback((enabled: boolean) => {
    setAutostartState(enabled);
    setAutostart(enabled).catch((error) => {
      setAutostartState(!enabled);
      setFailed(String(error));
    });
  }, []);

  // Built by the backend with the location and user name removed; the user
  // decides where to paste it.
  const copyDiagnostics = useCallback(() => {
    diagnostics()
      .then((text) => navigator.clipboard.writeText(text))
      .then(() => setDiagnosticsState("copied"))
      .catch((error) => {
        logError("diagnostics")(error);
        setDiagnosticsState("error");
      });
  }, []);

  // Saves any change still waiting first, so it cannot overwrite what was
  // imported a moment later.
  const runImport = useCallback(() => {
    void flushSettings()
      .then(() => importSettings(importText))
      .then((imported) => {
        setConfig(imported);
        setImportText("");
        setImportOpen(false);
        setImportState("done");
      })
      .catch((error) => {
        const code = String(error);
        setImportState(code === "empty" || code === "invalid" ? code : "error");
        if (code !== "empty" && code !== "invalid") logError("import settings")(error);
      });
  }, [flushSettings, importText]);

  // Two clicks: the first arms the button, the second resets. Pinned and
  // recent apps stay; they belong to the user, not to the settings.
  const reset = useCallback(() => {
    if (!confirmingReset) {
      setConfirmingReset(true);
      resetTimer.current = window.setTimeout(() => setConfirmingReset(false), RESET_CONFIRM_MS);
      return;
    }
    window.clearTimeout(resetTimer.current);
    setConfirmingReset(false);
    defaultConfig()
      .then(({ pinned: _pinned, recent: _recent, shortcutsFolder: _folder, ...defaults }) =>
        // The folders and keywords the user added are theirs, too.
        update(config?.search ? {
          ...defaults,
          search: {
            ...defaults.search,
            folders: config.search.folders,
            excludedFolders: config.search.excludedFolders,
            keywords: config.search.keywords,
          },
        } : defaults),
      )
      .catch((error) => setFailed(String(error)));
  }, [confirmingReset, update]);

  const [iconPreview, setIconPreview] = useState<string | null>(null);
  const [iconProblem, setIconProblem] = useState<IconProblem | null>(null);
  const iconFile = config?.menuBarIconFile;
  useEffect(() => {
    let alive = true;
    setIconPreview(null);
    if (iconFile) {
      menuIconPreview(iconFile)
        .then((picture) => { if (alive) setIconPreview(picture); })
        .catch(() => { });
    }
    return () => { alive = false; };
  }, [iconFile]);

  const appearance = config?.appearance ?? "auto";
  useEffect(() => {
    getCurrentWindow().setTheme(windowTheme(appearance)).catch(logError("window theme"));
  }, [appearance]);

  if (!config) return <div className="window" />;
  const language = resolveLanguage(config.language, config.language === "auto" ? navigator.language : "");
  const t = textsFor(language);
  const durationFormat = new Intl.NumberFormat(config.language === "auto" ? navigator.language : config.language);
  const chooseFolder = () => {
    pickFolder(config.shortcutsFolder)
      .then((folder) => folder && update({ shortcutsFolder: folder }))
      .catch((error) => setFailed(String(error)));
  };
  const chooseClockTarget = () => {
    pickClockTarget(config.menuBarClockTarget ?? null, t.clockTargetApps, t.clockTargetAllFiles)
      .then((target) => target && update({ menuBarClockTarget: target }))
      .catch((error) => setFailed(String(error)));
  };
  const chooseMusicFolder = () => {
    pickFolder(config.menuBarMusicFolder ?? null)
      .then((folder) => folder && update({ menuBarMusicFolder: folder }))
      .catch((error) => setFailed(String(error)));
  };
  const chooseMenuIcon = () => {
    pickMenuIcon(config.menuBarIconFile ?? null, t.menuBarIconImages)
      .then((file) => {
        setIconProblem(null);
        if (file) update({ menuBarIconFile: file });
      })
      .catch((code) => setIconProblem(ICON_PROBLEMS.find((problem) => problem === code) ?? "save"));
  };
  const menuIcon = config.menuBarIcon ?? "windows";
  const iconShown = config.menuBarCircle ?? true;
  const ownMenuBarTheme = config.menuBarAppearance != null;
  // The island hangs in the menu bar; at rest it is a way to ask Veluna.
  const islandAvailable = config.menuBar;
  const islandShown = islandAvailable && (config.menuBarIsland ?? true);
  // Unless one was chosen, each style keeps its own place.
  const islandPosition = config.menuBarIslandPosition && config.menuBarIslandPosition !== "auto"
    ? config.menuBarIslandPosition
    : config.menuBarIslandStyle === "bubble" ? "right" : "center";
  // Separate from the island, the AI usage shows even while the island is hidden.
  const usageAvailable = config.menuBar && config.aiUsage;
  const usageSeparate = usageAvailable && (config.menuBarUsageSeparate ?? false);
  const usagePosition = config.menuBarUsagePosition && config.menuBarUsagePosition !== "auto"
    ? config.menuBarUsagePosition
    : "right";
  const usageGrouping = config.menuBarUsageGrouping ?? "together";
  // The border needs a capsule per AI. Elsewhere the classic design stands in
  // for it, and the saved choice stays as it was.
  const borderOffered = usageSeparate && usageGrouping === "capsules";
  const savedGauge = config.menuBarUsageGauge ?? "classic";
  const usageGauge = savedGauge === "border" && !borderOffered ? "classic" : savedGauge;
  const gaugeChoices: readonly UsageGauge[] = borderOffered ? ["classic", "ring", "border"] : ["classic", "ring"];
  const usageShown = usageAvailable && (usageSeparate || islandShown);
  const usageInNotch = !usageSeparate && config.menuBarIslandStyle !== "bubble";
  const usageManualSpacing = config.menuBarUsageManualSpacing ?? false;
  const playerShown = islandShown && config.menuBarMusic;
  const displays = windowsPreferences?.displays ?? [];
  const selectedDisplay = displays.find((display) => display.id.toLowerCase() === config.dockMonitor?.toLowerCase());
  const allDisplaysValue = "__all_displays__";
  const tileColorCount = Object.keys(config.iconTileColors ?? {}).length;
  const monitorChoices = [
    { value: "", label: t.dockMonitorAutomatic },
    { value: allDisplaysValue, label: t.dockMonitorAll },
    ...displays.map((display, index) => ({
      value: display.id,
      label: `${index + 1} · ${display.name} · ${display.width} × ${display.height}${display.primary ? ` · ${t.dockMonitorPrimary}` : ""}`,
    })),
  ];
  if (config.dockMonitor && !selectedDisplay) {
    monitorChoices.push({ value: config.dockMonitor, label: t.dockMonitorDisconnected });
  }
  const stageWallpaper = config.liveWallpaper ? STILLS[config.liveWallpaperWorld ?? "day"] : wallpaper ?? STILLS.evening;
  const themeChoices = THEMES.map((theme) => ({
    value: theme,
    label: themeName(t, theme),
    preview: <ThemePreview appearance={theme} wallpaper={stageWallpaper} />,
  }));
  const appWindow = getCurrentWindow();
  const results = findSettings(t, typed);
  const openFound = (result: Found) => {
    setSection(result.section);
    setFound(result);
  };
  const wallpaperApplied = (image: string | null, chosen: boolean) => {
    wallpaperRevision.current += 1;
    setWallpaper(image);
    // Both galleries read again which picture is the chosen one.
    setWallpaperChanges((changes) => changes + 1);
    // The chosen picture would stay hidden under the living one.
    if (chosen && config.liveWallpaper) update({ liveWallpaper: false });
  };

  return (
    <div className="window" style={{ "--wall": `url("${stageWallpaper}")` } as CSSProperties} lang={language} dir={language === "ar" || language === "fa" ? "rtl" : "ltr"}>
      <div className="caption">
        {([
          ["minimize", t.minimize, "M2.500 6h7", () => appWindow.minimize()],
          ["zoom", t.zoom, "M4.200 2.500h3.600a1.700 1.700 0 0 1 1.700 1.700v3.600a1.700 1.700 0 0 1-1.700 1.700H4.200a1.700 1.700 0 0 1-1.700-1.700V4.200a1.700 1.700 0 0 1 1.700-1.700Z", () => appWindow.toggleMaximize()],
          ["close", t.close, "m2.800 2.800 6.400 6.400m0-6.400L2.800 9.200", () => appWindow.close()],
        ] as const).map(([name, label, path, act]) => (
          <button type="button" key={name} data-act={name} aria-label={label} onClick={() => void act()}>
            <svg viewBox="0 0 12 12" width="12" height="12" fill="none" stroke="currentColor" strokeWidth="1.25" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={path} /></svg>
          </button>
        ))}
      </div>
      <aside className="sidebar" data-tauri-drag-region>
        <div className="find">
          <svg className="find-icon" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" aria-hidden="true">
            <circle cx="6.8" cy="6.8" r="4.3" /><path d="m10.2 10.2 3.3 3.3" />
          </svg>
          <input
            type="search"
            value={typed}
            placeholder={t.settingsFind}
            aria-label={t.settingsFind}
            spellCheck={false}
            onChange={(event) => setTyped(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape") setTyped("");
              if (event.key === "Enter" && results[0]) openFound(results[0]);
            }}
          />
          {typed ? (
            <button type="button" className="find-clear" aria-label={t.close} onClick={() => setTyped("")}>
              <svg viewBox="0 0 16 16" width="10" height="10" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="m4.5 4.5 7 7m0-7-7 7" /></svg>
            </button>
          ) : null}
        </div>
        <nav>
          {typed.trim() ? (
            results.length ? results.map((result) => (
              <button type="button" className="nav-item find-result" key={`${result.section} ${result.name}`} onClick={() => openFound(result)}>
                <SectionIcon section={result.section} />
                <span>{result.name}<small>{sectionTitle(t, result.section)}</small></span>
              </button>
            )) : <p className="find-none">{t.settingsFindNone}</p>
          ) : GROUPS.map(({ title, sections }) => (
            <div className="nav-group" key={title ?? "home"} role="group" aria-label={title ? t[title] : undefined}>
              {title ? <span className="nav-title" aria-hidden="true">{t[title]}</span> : null}
              {sections.map((id) => (
                <NavItem key={id} section={id} active={section === id} onSelect={() => { setSection(id); setChatting(false); }}>
                  {sectionTitle(t, id)}
                </NavItem>
              ))}
            </div>
          ))}
        </nav>
        <footer className="sidebar-footer">
          <UpdateTile t={t} />
          <div className="author">
            <img src={veluna} alt="" width={30} height={30} />
            <span><strong>Mirkomil Noraliyev</strong><span>{t.createdBy}</span></span>
          </div>
          <div className="sidebar-version"><span>Veluna</span><span>{version ? `v${version}` : ""}</span></div>
        </footer>
      </aside>

      <main className="content">
        <header className="content-title" data-tauri-drag-region>
          <SectionIcon section={section} size={30} />
          <span>{sectionTitle(t, section)}<small>{t.sectionAbout[ABOUT.indexOf(section)]}</small></span>
        </header>
        {chatting && section === "ai" ? <div className="chat-room"><Chat onBack={closeChat} /></div> : null}
        <div className="content-body" key={section} ref={page} hidden={(chatting && section === "ai") || undefined}>
          {section === "home" ? (
            <HomeSection config={config} texts={t} wallpaper={wallpaper} onChange={update} onAllWallpapers={() => openFound({ section: "appearance", name: t.wallpaperLiving })} />
          ) : section === "appearance" ? (
            <>
              <Stage part="home" config={config} wallpaper={stageWallpaper} title={sectionTitle(t, "home")} texts={t} moves={animations} />
              <LivingWallpapers
                texts={t}
                value={config.liveWallpaper ? config.liveWallpaperWorld ?? "day" : null}
                onChoose={(liveWallpaperWorld) => update({ liveWallpaper: true, liveWallpaperWorld })}
                folders={config.glassFolders ?? false}
                onFolders={(glassFolders) => update({ glassFolders })}
              />
              <Card>
                <VisualChoices<Appearance>
                  label={ownMenuBarTheme ? t.themeDock : t.theme}
                  columns={3}
                  value={config.appearance ?? "auto"}
                  options={themeChoices}
                  onChange={(appearance) => update({ appearance })}
                />
                <p className="card-note row-hint">{ownMenuBarTheme ? t.themeDockHint : t.themeHint}</p>
              </Card>
              <WallpaperGallery texts={t} living={config.liveWallpaper} selectionRevision={wallpaperChanges} onApplied={wallpaperApplied} />
              <OwnWallpapers texts={t} living={config.liveWallpaper} selectionRevision={wallpaperChanges} onApplied={wallpaperApplied} />
              <Fold title={t.menuBar} about={[t.menuBarThemeSame, t.menuBarWindowTint]}>
                <Row icon={<SettingIcon name="menu" />} label={t.menuBarThemeSame} hint={t.menuBarThemeSameHint}>
                  <Toggle
                    label={t.menuBarThemeSame}
                    checked={!ownMenuBarTheme}
                    // Turning it off starts from the dock's theme, so nothing
                    // changes on screen until another theme is chosen.
                    onChange={(same) => update({ menuBarAppearance: same ? null : config.appearance ?? "auto" })}
                  />
                </Row>
                <SubRow label={t.menuBarTheme} stacked open={ownMenuBarTheme}>
                  <VisualChoices<Appearance>
                    label={t.menuBarTheme}
                    hideLabel
                    columns={3}
                    value={config.menuBarAppearance ?? config.appearance ?? "auto"}
                    options={themeChoices}
                    onChange={(menuBarAppearance) => update({ menuBarAppearance })}
                  />
                </SubRow>
                {config.menuBar ? (
                  <Row icon={<SettingIcon name="tint" />} label={t.menuBarWindowTint} hint={t.menuBarWindowTintHint}>
                    <Toggle
                      label={t.menuBarWindowTint}
                      checked={config.menuBarWindowTint ?? false}
                      onChange={(menuBarWindowTint) => update({ menuBarWindowTint })}
                    />
                  </Row>
                ) : null}
              </Fold>
            </>
          ) : section === "dock" ? (
            <>
              <Stage part="dock" config={config} wallpaper={stageWallpaper} title={sectionTitle(t, "dock")} texts={t} moves={animations} />
              <Card>
                <Row icon={<SettingIcon name="indicators" />} label={t.size}>
                  <Slider
                    label={t.size}
                    value={config.iconSize}
                    min={ICON_SIZE.min}
                    max={ICON_SIZE.max}
                    onChange={(iconSize) => update({ iconSize })}
                  />
                </Row>
                <Row icon={<SettingIcon name="magnification" />} label={t.magnification} hint={t.magnificationHint}>
                  <Toggle
                    label={t.magnification}
                    checked={config.magnification}
                    onChange={(magnification) => update({ magnification })}
                  />
                </Row>
                <SubRow label={t.magnifiedSize} open={config.magnification}>
                  <Slider
                    label={t.magnifiedSize}
                    value={config.magnifiedSize}
                    min={config.iconSize}
                    max={MAX_MAGNIFIED_SIZE}
                    onChange={(magnifiedSize) => update({ magnifiedSize })}
                  />
                </SubRow>
                <VisualChoices<DockHidingMode>
                  label={t.dockHidingMode}
                  value={config.autoHide ? "automatic" : config.smartHide ? "intelligent" : "visible"}
                  options={[
                    { value: "visible", label: t.dockHidingVisible, hint: t.dockHidingVisibleHint, preview: <HidingPreview mode="visible" target="dock" wallpaper={stageWallpaper} /> },
                    { value: "automatic", label: t.dockHidingAutomatic, hint: t.dockHidingAutomaticHint, preview: <HidingPreview mode="automatic" target="dock" wallpaper={stageWallpaper} /> },
                    { value: "intelligent", label: t.dockHidingIntelligent, hint: t.dockHidingIntelligentHint, preview: <HidingPreview mode="intelligent" target="dock" wallpaper={stageWallpaper} /> },
                  ]}
                  onChange={(mode) => update({ autoHide: mode === "automatic", smartHide: mode === "intelligent" })}
                />
                <SubRow label={t.dockAutoHideSpeed} open={config.autoHide || (config.smartHide ?? false)}>
                  <Segmented<DockAutoHideSpeed>
                    label={t.dockAutoHideSpeed}
                    value={config.dockAutoHideSpeed ?? "fast"}
                    options={[
                      { value: "smooth", label: t.dockAutoHideSmooth },
                      { value: "normal", label: t.dockDensityNormal },
                      { value: "fast", label: t.genieSpeedFast },
                    ]}
                    onChange={(dockAutoHideSpeed) => update({ dockAutoHideSpeed })}
                  />
                </SubRow>
                <SubRow label={t.dockWindowGap} open={!config.autoHide && !(config.smartHide ?? false)}>
                  <Slider
                    label={t.dockWindowGap}
                    value={config.dockWindowGap ?? 8}
                    min={DOCK_WINDOW_GAP.min}
                    max={DOCK_WINDOW_GAP.max}
                    onChange={(dockWindowGap) => update({ dockWindowGap })}
                  />
                </SubRow>
              </Card>
              <Card>
                <VisualChoices<IconStyle>
                  label={t.iconStyle}
                  columns={2}
                  value={config.iconTiles ? config.iconTileStyle ?? "light" : "original"}
                  options={(
                    [
                      ["glass", t.iconStyleGlass, t.iconStyleGlassHint],
                      ["original", t.iconStyleOriginal, undefined],
                      ["light", t.iconStyleLight, t.iconStyleLightHint],
                      ["dark", t.iconStyleDark, undefined],
                      ["tinted", t.iconStyleTinted, undefined],
                    ] as const
                  ).map(([value, label, hint]) => ({ value, label, hint, preview: <IconStylePreview style={value} wallpaper={config.liveWallpaper ? STILLS[config.liveWallpaperWorld ?? "day"] : wallpaper ?? STILLS.evening} tint={config.iconTint ?? ""} tileScale={config.iconTileScale ?? ICON_TILE_SCALE.default} start={config.startIcon ?? "logo"} explorer={config.explorerIcon ?? "finder"} /> }))}
                  onChange={(style) => update(style === "original" ? { iconTiles: false } : { iconTiles: true, iconTileStyle: style })}
                />
                <SubRow label={t.iconTint} open={Boolean(config.iconTiles) && config.iconTileStyle === "tinted"}>
                  <TintSwatches
                    value={config.iconTint ?? ""}
                    auto={t.iconTintAuto}
                    custom={t.iconTintCustom}
                    onChange={(iconTint) => update({ iconTint })}
                  />
                </SubRow>
              </Card>
              <Fold title={t.dockCards} about={[t.dockClock, t.weatherShow, t.dockMusic]}>
                <DockCardsPreview
                  config={config}
                  locale={config.language === "auto" ? navigator.language : config.language}
                  wallpaper={stageWallpaper}
                />
                <p className="cards-hint">{t.dockCardsHint}</p>
                <Row label={t.dockClock} hint={t.dockClockHint}>
                  <Toggle
                    label={t.dockClock}
                    checked={config.dockClock ?? false}
                    onChange={(dockClock) => update({ dockClock })}
                  />
                </Row>
                <div id="weather-settings">
                  <WeatherSettings config={config} texts={t} onChange={update} wallpaper={wallpaper} />
                </div>
                <Row label={t.dockMusic} hint={t.dockMusicHint}>
                  <Toggle
                    label={t.dockMusic}
                    checked={config.dockMusic ?? false}
                    onChange={(dockMusic) => update({ dockMusic })}
                  />
                </Row>
                <SubRow label={t.menuBarPlayerStyle} stacked open={config.dockMusic ?? false}>
                  <VisualChoices<PlayerStyle>
                    label={t.menuBarPlayerStyle}
                    hideLabel
                    value={config.menuBarPlayerStyle ?? "classic"}
                    options={[
                      { value: "classic", label: t.menuBarPlayerStyleClassic, preview: <PlayerStylePreview style="classic" wallpaper={stageWallpaper} /> },
                      { value: "card", label: t.menuBarPlayerStyleCard, preview: <PlayerStylePreview style="card" wallpaper={stageWallpaper} /> },
                    ]}
                    onChange={(menuBarPlayerStyle) => update({ menuBarPlayerStyle })}
                  />
                </SubRow>
                <SubRow
                  label={t.menuBarIslandDarkPopups}
                  hint={t.menuBarIslandDarkPopupsHint}
                  open={config.dockMusic ?? false}
                >
                  <Toggle
                    label={t.menuBarIslandDarkPopups}
                    checked={config.menuBarIslandDarkPopups ?? true}
                    onChange={(menuBarIslandDarkPopups) => update({ menuBarIslandDarkPopups })}
                  />
                </SubRow>
                <SubRow
                  label={t.menuBarLocalMusic}
                  hint={t.menuBarLocalMusicHint}
                  open={config.dockMusic ?? false}
                >
                  <Toggle
                    label={t.menuBarLocalMusic}
                    checked={config.menuBarLocalMusic ?? true}
                    onChange={(menuBarLocalMusic) => update({ menuBarLocalMusic })}
                  />
                </SubRow>
                <SubRow
                  label={t.menuBarMusicFolder}
                  hint={config.menuBarMusicFolder ?? t.menuBarMusicFolderDefault}
                  open={config.dockMusic ?? false}
                >
                  <div className="push-group">
                    {config.menuBarMusicFolder ? (
                      <button type="button" className="push" onClick={() => update({ menuBarMusicFolder: null })}>
                        {t.menuBarMusicFolderReset}
                      </button>
                    ) : null}
                    <button type="button" className="push" onClick={chooseMusicFolder}>
                      {t.menuBarMusicFolderChoose}
                    </button>
                  </div>
                </SubRow>
                <Row label={t.dockUsage} hint={t.dockUsageHint}>
                  <Toggle
                    label={t.dockUsage}
                    checked={config.dockUsage ?? false}
                    onChange={(dockUsage) => update({ dockUsage })}
                  />
                </Row>
                <SubRow label={t.menuBarIslandAiNotices} hint={t.menuBarIslandAiNoticesHint} open={config.dockUsage ?? false}>
                  <Toggle
                    label={t.menuBarIslandAiNotices}
                    checked={config.menuBarIslandAiNotices ?? false}
                    onChange={(menuBarIslandAiNotices) => update({ menuBarIslandAiNotices })}
                  />
                </SubRow>
                <Row label={t.dockSystemMonitor} hint={t.dockSystemMonitorHint}>
                  <Toggle
                    label={t.dockSystemMonitor}
                    checked={config.dockSystemMonitor ?? false}
                    onChange={(dockSystemMonitor) => update({ dockSystemMonitor })}
                  />
                </Row>
                <Row label={t.dockShelf} hint={t.dockShelfHint}>
                  <Toggle
                    label={t.dockShelf}
                    checked={config.dockShelf ?? false}
                    onChange={(dockShelf) => update({ dockShelf })}
                  />
                </Row>
                <DockQuoteRows t={t} config={config} update={update} />
                <Row label={t.dockStatus} hint={t.dockStatusHint}>
                  <Toggle
                    label={t.dockStatus}
                    checked={config.dockStatus ?? false}
                    onChange={(dockStatus) => update({ dockStatus })}
                  />
                </Row>
                <SubRow label={t.accessoryBattery} hint={t.accessoryBatteryHint} open={config.dockStatus ?? false}>
                  <Toggle
                    label={t.accessoryBattery}
                    checked={config.accessoryBattery ?? false}
                    onChange={(accessoryBattery) => update({ accessoryBattery })}
                  />
                </SubRow>
                <SubRow label={t.menuBarNotifications} hint={t.menuBarNotificationsHint} open={config.dockStatus ?? false}>
                  <Toggle
                    label={t.menuBarNotifications}
                    checked={config.menuBarNotifications ?? false}
                    onChange={(menuBarNotifications) => update({ menuBarNotifications })}
                  />
                </SubRow>
              </Fold>
              <Fold title={t.groupAppearance} about={[t.dockPosition, t.dockDensity, t.dockEdgeGap]}>
                <VisualChoices<DockPosition>
                  label={t.dockPosition}
                  value={config.dockPosition}
                  options={[
                    { value: "left", label: t.dockPositionLeft, preview: <DockPreview position="left" iconSize={config.iconSize} wallpaper={stageWallpaper} /> },
                    { value: "bottom", label: t.dockPositionBottom, preview: <DockPreview position="bottom" iconSize={config.iconSize} wallpaper={stageWallpaper} /> },
                    { value: "right", label: t.dockPositionRight, preview: <DockPreview position="right" iconSize={config.iconSize} wallpaper={stageWallpaper} /> },
                  ]}
                  onChange={(dockPosition) => update({ dockPosition })}
                />
                <VisualChoices<DockDensity>
                  label={t.dockDensity}
                  value={config.dockDensity ?? "normal"}
                  options={[
                    { value: "compact", label: t.dockDensityCompact, preview: <DockDensityPreview density="compact" /> },
                    { value: "normal", label: t.dockDensityNormal, preview: <DockDensityPreview density="normal" /> },
                    { value: "spacious", label: t.dockDensitySpacious, preview: <DockDensityPreview density="spacious" /> },
                  ]}
                  onChange={(dockDensity) => update({ dockDensity })}
                />
                <Row label={t.dockEdgeGap}>
                  <Slider label={t.dockEdgeGap} value={config.dockEdgeGap ?? 8}
                    min={DOCK_EDGE_GAP.min} max={DOCK_EDGE_GAP.max}
                    onChange={(dockEdgeGap) => update({ dockEdgeGap })} />
                </Row>
                <Row icon={<SettingIcon name="indicators" />} label={t.showIndicators}>
                  <Toggle
                    label={t.showIndicators}
                    checked={config.showIndicators}
                    onChange={(showIndicators) => update({ showIndicators })}
                  />
                </Row>
                <Row icon={<SettingIcon name="bounce" />} label={t.bounceOnOpen}>
                  <Toggle
                    label={t.bounceOnOpen}
                    checked={config.bounceOnOpen}
                    onChange={(bounceOnOpen) => update({ bounceOnOpen })}
                  />
                </Row>
                <Row icon={<SettingIcon name="shimmer" />} label={t.dockShimmer} hint={t.dockShimmerHint}>
                  <Toggle
                    label={t.dockShimmer}
                    checked={config.dockShimmer ?? true}
                    onChange={(dockShimmer) => update({ dockShimmer })}
                  />
                </Row>
              </Fold>
              <Fold title={t.groupIcons} about={[t.dockItems, t.iconTileScale, t.startIcon]}>
                <FeatureTiles
                  label={t.dockItems}
                  columns={4}
                >
                  <FeatureTile key="start" label={t.showStart} preview={<DockItemPreview item="start" />} checked={config.showStart ?? true} onChange={(showStart) => update({ showStart })} />
                  <FeatureTile key="explorer" label={t.pinExplorer} hint={t.pinExplorerHint} preview={<DockItemPreview item={(config.explorerIcon ?? "finder") === "finder" ? "finder" : "explorer"} />} checked={config.pinExplorer ?? true} onChange={(pinExplorer) => update({ pinExplorer })} />
                  <FeatureTile key="downloads" label={t.showDownloads} preview={<DockItemPreview item="downloads" />} checked={config.showDownloads ?? true} onChange={(showDownloads) => update({ showDownloads })} />
                  <FeatureTile key="trash" label={t.showTrash} preview={<DockItemPreview item="trash" />} checked={config.showTrash ?? true} onChange={(showTrash) => update({ showTrash })} />
                </FeatureTiles>
                <SubRow
                  stacked
                  label={t.iconTileScale}
                  hint={t.iconTileScaleHint}
                  open={Boolean(config.iconTiles)}
                >
                  <div className="slider-with-reset">
                    <Slider
                      label={t.iconTileScale}
                      value={config.iconTileScale ?? ICON_TILE_SCALE.default}
                      min={ICON_TILE_SCALE.min}
                      max={ICON_TILE_SCALE.max}
                      unit="%"
                      onChange={(iconTileScale) => update({ iconTileScale })}
                    />
                    <button
                      type="button"
                      className="push"
                      disabled={(config.iconTileScale ?? ICON_TILE_SCALE.default) === ICON_TILE_SCALE.default}
                      onClick={() => update({ iconTileScale: ICON_TILE_SCALE.default })}
                    >
                      {t.iconTileScaleReset}
                    </button>
                  </div>
                </SubRow>
                <SubRow label={t.iconTileColors} hint={t.iconTileColorsHint} open={Boolean(config.iconTiles)}>
                  {tileColorCount > 0 ? (
                    <button type="button" className="push" onClick={() => update({ iconTileColors: {} })}>
                      {t.iconTileColorsReset.replace("{count}", String(tileColorCount))}
                    </button>
                  ) : null}
                </SubRow>
                <VisualChoices<ExplorerIcon>
                  label={t.explorerIcon}
                  value={config.explorerIcon ?? "finder"}
                  options={[
                    { value: "native", label: t.explorerIconNative, preview: <DockIconPreview item="explorer" /> },
                    { value: "finder", label: t.explorerIconFinder, preview: <DockIconPreview item="finder" /> },
                  ]}
                  onChange={(explorerIcon) => update({ explorerIcon })}
                />
                <VisualChoices<StartIcon>
                  label={t.startIcon}
                  value={config.startIcon ?? "logo"}
                  options={[
                    { value: "tile", label: t.startIconTile, preview: <DockIconPreview item="start" /> },
                    { value: "logo", label: t.startIconLogo, preview: <DockIconPreview item="start-logo" /> },
                  ]}
                  onChange={(startIcon) => update({ startIcon })}
                />
                <Row icon={<SettingIcon name="folder" />} label={t.shortcutsFolder} hint={config.shortcutsFolder ?? t.shortcutsFolderHint}>
                  <div className="push-group">
                    {config.shortcutsFolder ? (
                      <button type="button" className="push" onClick={() => update({ shortcutsFolder: null })}>
                        {t.shortcutsFolderRemove}
                      </button>
                    ) : null}
                    <button type="button" className="push" onClick={chooseFolder}>
                      {t.shortcutsFolderChoose}
                    </button>
                  </div>
                </Row>
              </Fold>
              <Fold title={t.groupBehavior} about={[t.windowSwitcher, t.desktopMenu, t.showRecents]}>
                <Row icon={<SettingIcon name="switcher" />} label={t.windowSwitcher} hint={t.windowSwitcherHint}>
                  <Toggle
                    label={t.windowSwitcher}
                    checked={config.windowSwitcher ?? true}
                    onChange={(windowSwitcher) => update({ windowSwitcher })}
                  />
                </Row>
                <Row icon={<SettingIcon name="contextMenu" />} label={t.desktopMenu} hint={t.desktopMenuHint}>
                  <Toggle
                    label={t.desktopMenu}
                    checked={config.desktopMenu ?? true}
                    onChange={(desktopMenu) => update({ desktopMenu })}
                  />
                </Row>
                <Row icon={<SettingIcon name="recents" />} label={t.showRecents} hint={t.showRecentsHint}>
                  <Toggle
                    label={t.showRecents}
                    checked={config.showRecents}
                    onChange={(showRecents) => update({ showRecents })}
                  />
                </Row>
                <Row icon={<SettingIcon name="divider" />} label={t.separatePinned} hint={t.separatePinnedHint}>
                  <Toggle
                    label={t.separatePinned}
                    checked={config.separatePinned ?? true}
                    onChange={(separatePinned) => update({ separatePinned })}
                  />
                </Row>
                <Row icon={<SettingIcon name="jumpList" />} label={t.jumpLists} hint={t.jumpListsHint}>
                  <Toggle
                    label={t.jumpLists}
                    checked={config.jumpLists}
                    onChange={(jumpLists) => update({ jumpLists })}
                  />
                </Row>
              </Fold>
              <Fold title={t.mascot} about={[t.mascotCharacter, t.mascotAlwaysVisible]}>
                <Row icon={<SettingIcon name="mascot" />} label={t.mascot} hint={t.mascotHint}>
                  <Toggle
                    label={t.mascot}
                    checked={config.companion ?? false}
                    onChange={(companion) => update({ companion })}
                  />
                </Row>
                <SubRow label={t.mascotCharacter} stacked open={config.companion ?? false}>
                  <VisualChoices<MascotCharacter>
                    label={t.mascotCharacter}
                    hideLabel
                    columns={4}
                    value={config.mascotCharacter ?? "santa"}
                    options={[
                      { value: "santa", label: t.mascotSanta, preview: <MascotPreview character="santa" enabled={animations && config.companion} /> },
                      { value: "crab", label: t.mascotCrab, preview: <MascotPreview character="crab" enabled={animations && config.companion} /> },
                      { value: "cat", label: t.mascotCat, preview: <MascotPreview character="cat" enabled={animations && config.companion} /> },
                      { value: "fox", label: t.mascotFox, preview: <MascotPreview character="fox" enabled={animations && config.companion} /> },
                      { value: "capybara", label: t.mascotCapybara, preview: <MascotPreview character="capybara" enabled={animations && config.companion} /> },
                      { value: "mochi", label: t.mascotMochi, preview: <MascotPreview character="mochi" enabled={animations && config.companion} /> },
                      { value: "girl", label: t.mascotGirl, preview: <MascotPreview character="girl" enabled={animations && config.companion} /> },
                    ]}
                    onChange={(mascotCharacter) => update({ mascotCharacter }, true)}
                    onReselect={(mascotCharacter) => update({ mascotCharacter }, true)}
                  />
                </SubRow>
                <SubRow label={t.mascotAlwaysVisible} hint={t.mascotAlwaysVisibleHint} open={config.companion ?? false}>
                  <Toggle
                    label={t.mascotAlwaysVisible}
                    checked={config.mascotAlwaysVisible ?? true}
                    onChange={(mascotAlwaysVisible) => update({ mascotAlwaysVisible })}
                  />
                </SubRow>
                <SubRow label={t.mascotBreak} hint={t.mascotBreakHint} open={config.companion ?? false}>
                  <Toggle
                    label={t.mascotBreak}
                    checked={config.mascotBreakReminder ?? false}
                    onChange={(mascotBreakReminder) => update({ mascotBreakReminder })}
                  />
                </SubRow>
              </Fold>
              <Fold title={t.dockMonitor} about={[t.dockMonitor]}>
                <Row label={t.dockMonitor}>
                  <Select label={t.dockMonitor} value={config.dockAllDisplays ? allDisplaysValue : selectedDisplay?.id ?? config.dockMonitor ?? ""}
                    options={monitorChoices} onChange={(dockMonitor) => update(dockMonitor === allDisplaysValue
                      ? { dockAllDisplays: true }
                      : { dockAllDisplays: false, dockMonitor: dockMonitor || null })} />
                </Row>
                {(displays.length !== 1 || config.dockApps === "display") && (
                  <Row label={t.dockApps} hint={t.dockAppsHint}>
                    <Select<DockApps> label={t.dockApps} value={config.dockApps ?? "all"}
                      options={[{ value: "all", label: t.dockAppsAll }, { value: "display", label: t.dockAppsDisplay }]}
                      onChange={(dockApps) => update({ dockApps })} />
                  </Row>
                )}
                {(displays.length > 1 || config.startOnPointerDisplay) && (
                  <Row label={t.startOnPointerDisplay} hint={t.startOnPointerDisplayHint}>
                    <Toggle label={t.startOnPointerDisplay} checked={config.startOnPointerDisplay ?? false}
                      onChange={(startOnPointerDisplay) => update({ startOnPointerDisplay })} />
                  </Row>
                )}
                <SubRow
                  label={t.dockPositionByDisplay}
                  hint={t.dockPositionByDisplayHint}
                  stacked
                  open={Boolean(config.dockAllDisplays && displays.length > 1)}
                >
                  <div className="display-positions">
                    {displays.map((display, index) => {
                      const title = `${index + 1} · ${display.name}`;
                      const meta = `${display.width} × ${display.height}${display.primary ? ` · ${t.dockMonitorPrimary}` : ""}`;
                      return (
                        <div className="display-position-row" key={display.id}>
                          <div className="display-position-info">
                            <span className="display-position-name">{title}</span>
                            <span className="display-position-meta">{meta}</span>
                          </div>
                          <Segmented<DisplayPositionChoice>
                            label={`${t.dockPositionByDisplay}: ${title}`}
                            value={displayPositionOf(config.dockPositionByDisplay, display.id)}
                            options={[
                              { value: "default", label: t.dockPositionDefault },
                              { value: "left", label: t.dockPositionLeft },
                              { value: "bottom", label: t.dockPositionBottom },
                              { value: "right", label: t.dockPositionRight },
                            ]}
                            onChange={(choice) => update({
                              dockPositionByDisplay: withDisplayPosition(
                                config.dockPositionByDisplay,
                                display.id,
                                choice,
                              ),
                            })}
                          />
                        </div>
                      );
                    })}
                  </div>
                </SubRow>
              </Fold>
            </>
          ) : section === "windows" ? (
            <>
              <Stage part="windows" config={config} wallpaper={stageWallpaper} title={sectionTitle(t, "windows")} texts={t} moves={animations} />
              <Card>
                <Row icon={<SettingIcon name="contextMenu" />} label={t.quickLook} hint={t.quickLookHint}>
                  <Toggle
                    label={t.quickLook}
                    checked={config.quickLook ?? true}
                    onChange={(quickLook) => update({ quickLook })}
                  />
                </Row>
              </Card>
              <Card>
                <Row icon={<SettingIcon name="genie" />} label={t.genie} hint={t.genieHint}>
                  <Toggle
                    label={t.genie}
                    checked={config.genie}
                    onChange={(genie) => update({ genie })}
                  />
                </Row>
                <SubRow label={t.genieSpeed} open={config.genie} stacked>
                  <VisualChoices<GenieSpeed>
                    label={t.genieSpeed}
                    hideLabel
                    value={config.genieSpeed}
                    options={[
                      { value: "normal", label: t.genieSpeedNormal, preview: <SpeedPreview speed="normal" />, detail: `${durationFormat.format(0.5)} s` },
                      { value: "fast", label: t.genieSpeedFast, preview: <SpeedPreview speed="fast" />, detail: `${durationFormat.format(0.35)} s` },
                      { value: "faster", label: t.genieSpeedFaster, preview: <SpeedPreview speed="faster" />, detail: `${durationFormat.format(0.25)} s` },
                    ]}
                    onChange={(genieSpeed) => update({ genieSpeed })}
                  />
                </SubRow>
                <SubRow label={t.genieOff} hint={t.genieOffHint} open={config.genie && !animations}>
                  <button type="button" className="push" onClick={() => void openAnimationSettings()}>
                    {t.genieOffAction}
                  </button>
                </SubRow>
              </Card>
              <Card title={t.windowPreviews}>
                <VisualChoices<WindowPreviews>
                  label={t.windowPreviews}
                  hideLabel
                  value={config.windowPreviews ?? "multiple"}
                  options={[
                    { value: "always", label: t.windowPreviewsAlways, detail: t.windowPreviewsAlwaysHint, preview: <HoverPreview mode="always" wallpaper={stageWallpaper} /> },
                    { value: "multiple", label: t.windowPreviewsMultiple, detail: t.windowPreviewsMultipleHint, preview: <HoverPreview mode="multiple" wallpaper={stageWallpaper} /> },
                    { value: "never", label: t.windowPreviewsNever, detail: t.windowPreviewsNeverHint, preview: <HoverPreview mode="never" wallpaper={stageWallpaper} /> },
                  ]}
                  onChange={(windowPreviews) => update({ windowPreviews })}
                />
              </Card>
              <Fold title={t.groupBehavior} about={[t.showMinimized, t.clickShowsWindows, t.showOtherWorkspaces]}>
                <Row icon={<SettingIcon name="windows" />} label={t.showMinimized} hint={t.showMinimizedHint}>
                  <Toggle
                    label={t.showMinimized}
                    checked={config.showMinimized}
                    onChange={(showMinimized) => update({ showMinimized })}
                  />
                </Row>
                <Row label={t.clickShowsWindows} hint={t.clickShowsWindowsHint}>
                  <Toggle
                    label={t.clickShowsWindows}
                    checked={config.clickShowsWindows ?? true}
                    onChange={(clickShowsWindows) => update({ clickShowsWindows })}
                  />
                </Row>
                <Row label={t.showOtherWorkspaces} hint={t.showOtherWorkspacesHint}>
                  <Toggle
                    label={t.showOtherWorkspaces}
                    checked={config.showOtherWorkspaces ?? false}
                    onChange={(showOtherWorkspaces) => update({ showOtherWorkspaces })}
                  />
                </Row>
              </Fold>
            </>
          ) : section === "menubar" ? (
            <>
              <Stage part="menubar" config={config} wallpaper={stageWallpaper} title={sectionTitle(t, "menubar")} texts={t} moves={animations} />
              <Card>
                <Row icon={<SettingIcon name="menu" />} label={t.menuBarShow} hint={t.menuBarHint}>
                  <Toggle
                    label={t.menuBarShow}
                    checked={config.menuBar}
                    onChange={(menuBar) => update({ menuBar })}
                  />
                </Row>
                <SubRow label={t.menuBarHidingMode} stacked open={config.menuBar}>
                  <VisualChoices<DockHidingMode>
                    label={t.menuBarHidingMode}
                    hideLabel
                    value={config.menuBarAutoHide ? "automatic" : config.menuBarSmartHide ? "intelligent" : "visible"}
                    options={[
                      { value: "visible", label: t.dockHidingVisible, hint: t.menuBarHidingVisibleHint, preview: <HidingPreview mode="visible" target="bar" wallpaper={stageWallpaper} /> },
                      { value: "automatic", label: t.dockHidingAutomatic, hint: t.menuBarAutoHideHint, preview: <HidingPreview mode="automatic" target="bar" wallpaper={stageWallpaper} /> },
                      { value: "intelligent", label: t.dockHidingIntelligent, hint: t.menuBarHidingIntelligentHint, preview: <HidingPreview mode="intelligent" target="bar" wallpaper={stageWallpaper} /> },
                    ]}
                    onChange={(mode) => update({ menuBarAutoHide: mode === "automatic", menuBarSmartHide: mode === "intelligent" })}
                  />
                </SubRow>
              </Card>
              {config.menuBar ? (
                <>
                  <Card title={t.menuBarContent}>
                    <FeatureTiles label={t.menuBarContent} hideLabel>
                      <FeatureTile key="music" label={t.menuBarMusic} hint={t.menuBarMusicHint} preview={<MusicTilePreview />} checked={config.menuBarMusic} onChange={(menuBarMusic) => update({ menuBarMusic })} />
                      <FeatureTile key="ai" label={t.aiUsage} hint={t.aiUsageHint} preview={<UsageTilePreview />} checked={config.aiUsage} onChange={(aiUsage) => update({ aiUsage })} />
                      <FeatureTile key="accessories" label={t.accessoryBattery} hint={t.accessoryBatteryHint} preview={<AccessoriesTilePreview />} checked={config.accessoryBattery} onChange={(accessoryBattery) => update({ accessoryBattery })} />
                      <FeatureTile key="monitor" label={t.menuBarSystemMonitor} hint={t.menuBarSystemMonitorHint} preview={<MonitorTilePreview />} checked={config.menuBarSystemMonitor ?? false} onChange={(menuBarSystemMonitor) => update({ menuBarSystemMonitor })} />
                      <FeatureTile key="notifications" label={t.menuBarNotifications} hint={t.menuBarNotificationsHint} preview={<NotificationsTilePreview />} checked={config.menuBarNotifications ?? false} onChange={(menuBarNotifications) => update({ menuBarNotifications })} />
                      <FeatureTile key="displays" label={t.menuBarAllDisplays} hint={t.menuBarAllDisplaysHint} preview={<DisplaysTilePreview />} checked={config.menuBarAllDisplays ?? true} onChange={(menuBarAllDisplays) => update({ menuBarAllDisplays })} />
                    </FeatureTiles>
                    <Row label={t.menuBarSigns} hint={t.menuBarSignsHint}>
                      <Toggle
                        label={t.menuBarSigns}
                        checked={config.menuBarExtras ?? false}
                        onChange={(menuBarExtras) => update({ menuBarExtras })}
                      />
                    </Row>
                  </Card>
                  <Fold title={t.menuBarLook} about={[t.menuBarClockFormat, t.clockTarget]}>
                    <Row label={t.menuBarClockFormat}>
                      <Segmented<ClockFormat>
                        label={t.menuBarClockFormat}
                        value={config.menuBarClockFormat ?? "full"}
                        options={[
                          { value: "full", label: t.menuBarClockFull },
                          { value: "day", label: t.menuBarClockDay },
                          { value: "time", label: t.menuBarClockTime },
                        ]}
                        onChange={(menuBarClockFormat) => update({ menuBarClockFormat })}
                      />
                    </Row>
                    <SubRow label={t.menuBarClockSize} open={config.menuBarExtras ?? false}>
                      <Slider
                        label={t.menuBarClockSize}
                        value={config.menuBarClockSize ?? 13}
                        min={11}
                        max={16}
                        onChange={(menuBarClockSize) => update({ menuBarClockSize })}
                      />
                    </SubRow>
                    <SubRow label={t.menuBarIconSize} open={config.menuBarExtras ?? false}>
                      <Slider
                        label={t.menuBarIconSize}
                        value={config.menuBarIconSize ?? 15}
                        min={12}
                        max={18}
                        onChange={(menuBarIconSize) => update({ menuBarIconSize })}
                      />
                    </SubRow>
                    <SubRow label={t.menuBarIconSpacing} open={config.menuBarExtras ?? false}>
                      <Slider
                        label={t.menuBarIconSpacing}
                        value={config.menuBarIconSpacing ?? 16}
                        min={4}
                        max={32}
                        onChange={(menuBarIconSpacing) => update({ menuBarIconSpacing })}
                      />
                    </SubRow>
                    <SubRow label={t.clockTarget} hint={config.menuBarClockTarget ?? t.clockTargetDefault} open={config.menuBar}>
                      <div className="push-group">
                        {config.menuBarClockTarget ? (
                          <button type="button" className="push" onClick={() => update({ menuBarClockTarget: null })}>
                            {t.clockTargetReset}
                          </button>
                        ) : null}
                        <button type="button" className="push" onClick={chooseClockTarget}>
                          {t.clockTargetChoose}
                        </button>
                      </div>
                    </SubRow>
                  </Fold>
                      <QuotesCard t={t} config={config} update={update} />
                  <Fold title={t.menuBarExtras} about={[t.menuBarCircle, t.menuBarIconStyle, t.menuBarCircleMenu]}>
                    <Row label={t.menuBarCircle}>
                      <Toggle
                        label={t.menuBarCircle}
                        checked={config.menuBarCircle ?? true}
                        onChange={(menuBarCircle) => update({ menuBarCircle })}
                      />
                    </Row>
                    <SubRow label={t.menuBarIconStyle} stacked open={iconShown}>
                      <VisualChoices<MenuBarIcon>
                        label={t.menuBarIconStyle}
                        hideLabel
                        columns={4}
                        value={menuIcon}
                        options={[
                          { value: "ring", label: t.menuBarIconRing, preview: <MenuIconPreview icon="ring" /> },
                          { value: "windows", label: t.menuBarIconWindows, preview: <MenuIconPreview icon="windows" /> },
                          { value: "custom", label: t.menuBarIconCustom, preview: <MenuIconPreview icon="custom" picture={iconPreview} /> },
                        ]}
                        onChange={(menuBarIcon) => { setIconProblem(null); update({ menuBarIcon }); }}
                      />
                    </SubRow>
                    <SubRow
                      label={t.menuBarIconFile}
                      hint={iconProblem ? `${t[ICON_PROBLEM_TEXTS[iconProblem]]} ${t.menuBarIconRules}` : t.menuBarIconRules}
                      open={iconShown && menuIcon === "custom"}
                    >
                      <div className="push-group">
                        {config.menuBarIconFile ? (
                          <button type="button" className="push" onClick={() => { setIconProblem(null); update({ menuBarIconFile: null }); }}>
                            {t.menuBarIconRemove}
                          </button>
                        ) : null}
                        <button type="button" className="push" onClick={chooseMenuIcon}>
                          {t.menuBarIconChoose}
                        </button>
                      </div>
                    </SubRow>
                    <SubRow label={t.menuBarCircleMenu} hint={t.menuBarCircleMenuHint} open={config.menuBarCircle ?? true}>
                      <Toggle
                        label={t.menuBarCircleMenu}
                        checked={config.menuBarCircleMenu ?? true}
                        onChange={(menuBarCircleMenu) => update({ menuBarCircleMenu })}
                      />
                    </SubRow>
                    <SubRow
                      label={t.menuBarCircleExtraActions}
                      hint={t.menuBarCircleExtraActionsHint}
                      open={(config.menuBarCircle ?? true) && (config.menuBarCircleMenu ?? true)}
                    >
                      <Toggle
                        label={t.menuBarCircleExtraActions}
                        checked={config.menuBarCircleExtraActions ?? false}
                        onChange={(menuBarCircleExtraActions) => update({ menuBarCircleExtraActions })}
                      />
                    </SubRow>
                  </Fold>
                  <Fold title={t.menuBarMusic} about={[t.menuBarLocalMusic, t.menuBarMusicFolder]}>
                    <SubRow
                      label={t.menuBarLocalMusic}
                      hint={t.menuBarLocalMusicHint}
                      open={config.menuBar && config.menuBarMusic}
                    >
                      <Toggle
                        label={t.menuBarLocalMusic}
                        checked={config.menuBarLocalMusic ?? true}
                        onChange={(menuBarLocalMusic) => update({ menuBarLocalMusic })}
                      />
                    </SubRow>
                    <SubRow
                      label={t.menuBarMusicFolder}
                      hint={config.menuBarMusicFolder ?? t.menuBarMusicFolderDefault}
                      open={config.menuBar && config.menuBarMusic}
                    >
                      <div className="push-group">
                        {config.menuBarMusicFolder ? (
                          <button type="button" className="push" onClick={() => update({ menuBarMusicFolder: null })}>
                            {t.menuBarMusicFolderReset}
                          </button>
                        ) : null}
                        <button type="button" className="push" onClick={chooseMusicFolder}>
                          {t.menuBarMusicFolderChoose}
                        </button>
                      </div>
                    </SubRow>
                    <SubRow label={t.menuBarDimInactive} hint={t.menuBarDimInactiveHint} open={config.menuBar && (config.menuBarAllDisplays ?? true)}>
                      <Toggle
                        label={t.menuBarDimInactive}
                        checked={config.menuBarDimInactive ?? false}
                        onChange={(menuBarDimInactive) => update({ menuBarDimInactive })}
                      />
                    </SubRow>
                  </Fold>
                </>
              ) : null}
            </>
          ) : section === "island" ? (
            <>
              <Stage part="island" config={config} wallpaper={stageWallpaper} title={sectionTitle(t, "island")} texts={t} moves={animations} />
              <Card>
                {islandAvailable ? null : <p className="card-note row-hint">{t.islandNeeds}</p>}
                <SubRow label={t.islandShow} hint={t.islandShowHint} open={islandAvailable}>
                  <Toggle
                    label={t.islandShow}
                    checked={config.menuBarIsland ?? true}
                    onChange={(menuBarIsland) => update({ menuBarIsland })}
                  />
                </SubRow>
                <SubRow
                  label={t.islandStyle}
                  stacked
                  open={islandShown}
                >
                  <VisualChoices<IslandStyle>
                    label={t.islandStyle}
                    hideLabel
                    value={config.menuBarIslandStyle}
                    options={[
                      { value: "notch", label: t.islandStyleNotch, preview: <IslandPreview style="notch" wallpaper={stageWallpaper} /> },
                      { value: "bubble", label: t.islandStyleBubble, preview: <IslandPreview style="bubble" wallpaper={stageWallpaper} /> },
                    ]}
                    onChange={(menuBarIslandStyle) => update({ menuBarIslandStyle })}
                  />
                </SubRow>
                <SubRow label={t.islandPosition} open={islandShown}>
                  <Segmented<IslandPosition>
                    label={t.islandPosition}
                    value={islandPosition}
                    options={[
                      { value: "left", label: t.islandPositionLeft },
                      { value: "center", label: t.islandPositionCenter },
                      { value: "right", label: t.islandPositionRight },
                    ]}
                    onChange={(menuBarIslandPosition) => update({ menuBarIslandPosition })}
                  />
                </SubRow>
                <SubRow
                  label={t.islandHoverExpand}
                  hint={t.islandHoverExpandHint}
                  open={islandShown || usageSeparate}
                >
                  <Toggle
                    label={t.islandHoverExpand}
                    checked={config.menuBarIslandHoverExpand ?? false}
                    onChange={(menuBarIslandHoverExpand) => update({ menuBarIslandHoverExpand })}
                  />
                </SubRow>
                <SubRow label={t.islandNews} hint={t.islandNewsHint} open={islandShown}>
                  <Toggle
                    label={t.islandNews}
                    checked={config.menuBarIslandNews ?? true}
                    onChange={(menuBarIslandNews) => update({ menuBarIslandNews })}
                  />
                </SubRow>
                <SubRow label={t.menuBarShelf} hint={t.menuBarShelfHint} open={config.menuBar}>
                  <Toggle
                    label={t.menuBarShelf}
                    checked={config.menuBarShelf ?? false}
                    onChange={(menuBarShelf) => update({ menuBarShelf })}
                  />
                </SubRow>
              </Card>
              {config.menuBar ? (
                <>
                  <Fold title={t.menuBarMusic} about={[t.musicVisualizer, t.menuBarPlayerStyle, t.menuBarIslandCoverTint]}>
                    <SubRow
                      label={t.musicVisualizer}
                      hint={t.musicVisualizerHint}
                      open={playerShown}
                      preview={
                        <MusicVisualizerPreview on={config.menuBarMusicVisualizer ?? false} />
                      }
                    >
                      <Toggle
                        label={t.musicVisualizer}
                        checked={config.menuBarMusicVisualizer ?? false}
                        onChange={(menuBarMusicVisualizer) => update({ menuBarMusicVisualizer })}
                      />
                    </SubRow>
                    <SubRow
                      label={t.menuBarIslandCoverTint}
                      hint={t.menuBarIslandCoverTintHint}
                      open={islandShown}
                    >
                      <Toggle
                        label={t.menuBarIslandCoverTint}
                        checked={config.menuBarIslandCoverTint ?? false}
                        onChange={(menuBarIslandCoverTint) => update({ menuBarIslandCoverTint })}
                      />
                    </SubRow>
                    <SubRow
                      label={t.menuBarIslandMerged}
                      hint={t.menuBarIslandMergedHint}
                      open={islandShown && config.menuBarIslandStyle !== "bubble"}
                    >
                      <Toggle
                        label={t.menuBarIslandMerged}
                        checked={config.menuBarIslandMerged ?? false}
                        onChange={(menuBarIslandMerged) => update({ menuBarIslandMerged })}
                      />
                    </SubRow>
                    <SubRow
                      label={t.menuBarIslandDarkPopups}
                      hint={t.menuBarIslandDarkPopupsHint}
                      open={islandShown || usageSeparate}
                    >
                      <Toggle
                        label={t.menuBarIslandDarkPopups}
                        checked={config.menuBarIslandDarkPopups ?? true}
                        onChange={(menuBarIslandDarkPopups) => update({ menuBarIslandDarkPopups })}
                      />
                    </SubRow>
                    <SubRow label={t.menuBarPlayerStyle} stacked open={playerShown}>
                      <VisualChoices<PlayerStyle>
                        label={t.menuBarPlayerStyle}
                        hideLabel
                        value={config.menuBarPlayerStyle ?? "classic"}
                        options={[
                          { value: "classic", label: t.menuBarPlayerStyleClassic, preview: <PlayerStylePreview style="classic" wallpaper={stageWallpaper} /> },
                          { value: "card", label: t.menuBarPlayerStyleCard, preview: <PlayerStylePreview style="card" wallpaper={stageWallpaper} /> },
                        ]}
                        onChange={(menuBarPlayerStyle) => update({ menuBarPlayerStyle })}
                      />
                    </SubRow>
                  </Fold>
                  <Fold title={t.aiUsage} about={[t.menuBarIslandAiNotices, t.menuBarUsageGauge, t.menuBarUsagePosition]}>
                    <SubRow label={t.menuBarIslandAiNotices} hint={t.menuBarIslandAiNoticesHint} open={config.menuBar}>
                      <Toggle
                        label={t.menuBarIslandAiNotices}
                        checked={config.menuBarIslandAiNotices ?? false}
                        onChange={(menuBarIslandAiNotices) => update({ menuBarIslandAiNotices })}
                      />
                    </SubRow>
                    <SubRow label={t.menuBarUsageSeparate} hint={t.menuBarUsageSeparateHint} open={usageAvailable}>
                      <Toggle
                        label={t.menuBarUsageSeparate}
                        checked={config.menuBarUsageSeparate ?? false}
                        onChange={(menuBarUsageSeparate) => update({ menuBarUsageSeparate })}
                      />
                    </SubRow>
                    <SubRow label={t.menuBarUsagePosition} open={usageSeparate}>
                      <Segmented<IslandPosition>
                        label={t.menuBarUsagePosition}
                        value={usagePosition}
                        options={[
                          { value: "left", label: t.islandPositionLeft },
                          { value: "center", label: t.islandPositionCenter },
                          { value: "right", label: t.islandPositionRight },
                        ]}
                        onChange={(menuBarUsagePosition) => update({ menuBarUsagePosition })}
                      />
                    </SubRow>
                    <SubRow label={t.menuBarUsageGrouping} open={usageSeparate}>
                      <Segmented<UsageGrouping>
                        label={t.menuBarUsageGrouping}
                        value={usageGrouping}
                        options={[
                          { value: "together", label: t.menuBarUsageGroupingTogether },
                          { value: "capsules", label: t.menuBarUsageGroupingCapsules },
                        ]}
                        onChange={(menuBarUsageGrouping) => update({ menuBarUsageGrouping })}
                      />
                    </SubRow>
                    <SubRow label={t.menuBarUsageGauge} stacked open={usageShown}>
                      <VisualChoices<UsageGauge>
                        label={t.menuBarUsageGauge}
                        hideLabel
                        value={usageGauge}
                        options={gaugeChoices.map((gauge) => ({
                          value: gauge,
                          label: gaugeName(t, gauge),
                          preview: <UsageGaugePreview gauge={gauge} notch={usageInNotch} wallpaper={stageWallpaper} />,
                        }))}
                        onChange={(menuBarUsageGauge) => update({ menuBarUsageGauge })}
                      />
                    </SubRow>
                    <SubRow label={t.menuBarUsagePercent} open={usageShown}>
                      <Toggle
                        label={t.menuBarUsagePercent}
                        checked={config.menuBarUsagePercent ?? true}
                        onChange={(menuBarUsagePercent) => update({ menuBarUsagePercent })}
                      />
                    </SubRow>
                    <SubRow label={t.menuBarUsageWeekly} hint={t.menuBarUsageWeeklyHint} open={usageShown && (config.menuBarUsagePercent ?? true)}>
                      <Toggle
                        label={t.menuBarUsageWeekly}
                        checked={config.menuBarUsageWeekly ?? false}
                        onChange={(menuBarUsageWeekly) => update({ menuBarUsageWeekly })}
                      />
                    </SubRow>
                    <SubRow label={t.menuBarUsageManualSpacing} open={usageShown}>
                      <Toggle
                        label={t.menuBarUsageManualSpacing}
                        checked={usageManualSpacing}
                        onChange={(menuBarUsageManualSpacing) => update({ menuBarUsageManualSpacing })}
                      />
                    </SubRow>
                    <SubRow label={t.menuBarUsageSpacing} open={usageShown && usageManualSpacing}>
                      <Slider
                        label={t.menuBarUsageSpacing}
                        value={config.menuBarUsageSpacing ?? 16}
                        min={USAGE_SPACING.min}
                        max={USAGE_SPACING.max}
                        onChange={(menuBarUsageSpacing) => update({ menuBarUsageSpacing })}
                      />
                    </SubRow>
                    <SubRow
                      label={t.menuBarUsageInnerSpacing}
                      hint={t.menuBarUsageInnerSpacingHint}
                      open={usageShown && usageManualSpacing}
                    >
                      <Slider
                        label={t.menuBarUsageInnerSpacing}
                        value={config.menuBarUsageInnerSpacing ?? 6}
                        min={USAGE_INNER_SPACING.min}
                        max={USAGE_INNER_SPACING.max}
                        onChange={(menuBarUsageInnerSpacing) => update({ menuBarUsageInnerSpacing })}
                      />
                    </SubRow>
                  </Fold>
                </>
              ) : null}
            </>
          ) : section === "care" ? (
            <CareSection config={config} t={t} language={language} onChange={update} />
          ) : section === "ai" ? (
            <AiSection config={config} t={t} onChat={() => setChatting(true)} onChange={update} flush={flushSettings} reload={reloadConfig} />
          ) : section === "search" ? (
            <>
            <Stage part="search" config={config} wallpaper={stageWallpaper} title={t.search} texts={t} />
            <SearchSection
              t={t}
              search={config.search}
              onChange={(patch) => update({ search: { ...config.search, ...patch } })}
              flush={flushSettings}
            />
            </>
          ) : (
            <>
              <Card>
                <Row icon={<SettingIcon name="start" />} label={t.autostart}>
                  <Toggle label={t.autostart} checked={autostart} onChange={changeAutostart} />
                </Row>
                <Row icon={<SettingIcon name="language" />} label={t.language}>
                  <Select<Language>
                    label={t.language}
                    value={config.language}
                    options={[
                      { value: "auto", label: t.languageAuto },
                      ...LANGUAGE_OPTIONS,
                    ]}
                    onChange={(language) => update({ language })}
                  />
                </Row>
                <Row icon={<SettingIcon name="performance" />} label={t.performance} hint={t.performanceHint}>
                  <Select<Performance>
                    label={t.performance}
                    value={config.performance ?? "auto"}
                    options={[
                      { value: "auto", label: t.performanceAuto },
                      { value: "full", label: t.performanceFull },
                      { value: "light", label: t.performanceLight },
                    ]}
                    onChange={(performance) => update({ performance })}
                  />
                </Row>
                <Row icon={<SettingIcon name="keepFast" />} label={t.keepFast} hint={t.keepFastHint}>
                  <Toggle
                    label={t.keepFast}
                    checked={config.keepFast ?? true}
                    onChange={(keepFast) => update({ keepFast })}
                  />
                </Row>
              </Card>
              <Card>
                <Row icon={<img src={veluna} alt="" width={20} height={20} />} label={version ? `Veluna ${version}` : "Veluna"} hint={`${t.createdBy} Mirkomil Noraliyev`}>
                  {null}
                </Row>
                <Row icon={<SettingIcon name="updates" />} label={t.checkUpdates} hint={t.checkUpdatesHint}>
                  <Toggle
                    label={t.checkUpdates}
                    checked={config.checkUpdates}
                    onChange={(checkUpdates) => update({ checkUpdates })}
                  />
                </Row>
                <UpdateRow t={t} locale={language} />
              </Card>
              <Card>
                <Row
                  icon={<SettingIcon name="clipboard" />}
                  label={t.diagnostics}
                  live={diagnosticsState !== ""}
                  hint={diagnosticsState === "copied" ? t.diagnosticsCopied
                    : diagnosticsState === "error" ? t.diagnosticsError : t.diagnosticsHint}
                >
                  <button type="button" className="push" onClick={copyDiagnostics}>
                    {t.diagnosticsCopy}
                  </button>
                </Row>
                <Row
                  icon={<SettingIcon name="importing" />}
                  label={t.importSettings}
                  live={importState !== ""}
                  hint={importState === "done" ? t.importSettingsDone
                    : importState === "empty" ? t.importSettingsEmpty
                    : importState === "invalid" ? t.importSettingsInvalid
                    : importState === "error" ? t.importSettingsError : t.importSettingsHint}
                >
                  <button type="button" className="push" onClick={() => { setImportOpen(!importOpen); setImportState(""); }}>
                    {importOpen ? t.importSettingsCancel : t.importSettingsOpen}
                  </button>
                </Row>
                <SubRow label={t.importSettingsPaste} open={importOpen} stacked>
                  <div className="import-settings">
                    <textarea
                      className="text-input"
                      rows={6}
                      dir="ltr"
                      spellCheck={false}
                      aria-label={t.importSettingsPaste}
                      value={importText}
                      onChange={(event) => setImportText(event.target.value)}
                    />
                    <button type="button" className="push push-primary" disabled={!importText.trim()} onClick={runImport}>
                      {t.importSettingsApply}
                    </button>
                  </div>
                </SubRow>
              </Card>
              <Card>
                <Row icon={<SettingIcon name="reset" />} label={t.reset} live={confirmingReset} hint={confirmingReset ? t.resetConfirmHint : t.resetHint}>
                  <button
                    type="button"
                    className={confirmingReset ? "push push-danger" : "push"}
                    onClick={reset}
                  >
                    {confirmingReset ? t.resetConfirm : t.resetButton}
                  </button>
                </Row>
              </Card>
            </>
          )}
          {failed ? (
            <div className="error" role="alert">
              <p>{t.saveError}</p>
              <details>
                <summary>{t.saveErrorDetails}</summary>
                <pre>{failed}</pre>
              </details>
              {pending.current ? <button type="button" className="push" onClick={() => void flushSettings()}>{t.saveRetry}</button> : null}
            </div>
          ) : null}
        </div>
      </main>
    </div>
  );
}

/** The order of `sectionAbout`. */
const ABOUT: readonly SectionId[] = ["home", "ai", "care", "appearance", "dock", "menubar", "island", "windows", "search", "system"];

/** The pages by what they are about: Veluna itself, what is on the screen, and the PC. */
const GROUPS: readonly { title: "navVeluna" | "navScreen" | "navWork" | null; sections: readonly SectionId[] }[] = [
  { title: null, sections: ["home"] },
  { title: "navVeluna", sections: ["ai", "care"] },
  { title: "navScreen", sections: ["appearance", "dock", "menubar", "island", "windows"] },
  { title: "navWork", sections: ["search", "system"] },
];

const ICON_PROBLEMS: readonly IconProblem[] = ["format", "size", "square", "dimensions", "save"];
/** What each refusal says. */
const ICON_PROBLEM_TEXTS = {
  format: "menuBarIconBadFormat",
  size: "menuBarIconTooBig",
  square: "menuBarIconNotSquare",
  dimensions: "menuBarIconBadSize",
  save: "menuBarIconSaveFailed",
} as const satisfies Record<IconProblem, keyof Texts>;

const THEMES: readonly Appearance[] = ["auto", "light", "dark", "frosted", "clear", "liquidGlass"];

function themeName(t: Texts, theme: Appearance): string {
  switch (theme) {
    case "auto":
      return t.themeAuto;
    case "light":
      return t.themeLight;
    case "dark":
      return t.themeDark;
    case "frosted":
      return t.themeFrosted;
    case "clear":
      return t.themeClear;
    case "liquidGlass":
      return t.themeLiquidGlass;
  }
}



type DisplayPositionChoice = "default" | DockPosition;

function displayPositionOf(
  overrides: Record<string, DockPosition> | undefined,
  displayId: string,
): DisplayPositionChoice {
  if (!overrides) return "default";
  const target = displayId.toLowerCase();
  const match = Object.entries(overrides).find(([id]) => id.toLowerCase() === target);
  return match ? match[1] : "default";
}

function withDisplayPosition(
  overrides: Record<string, DockPosition> | undefined,
  displayId: string,
  choice: DisplayPositionChoice,
): Record<string, DockPosition> {
  const target = displayId.toLowerCase();
  const next: Record<string, DockPosition> = {};
  for (const [id, position] of Object.entries(overrides ?? {})) {
    if (id.toLowerCase() !== target) next[id] = position;
  }
  if (choice !== "default") next[displayId] = choice;
  return next;
}

function gaugeName(t: Texts, gauge: UsageGauge): string {
  switch (gauge) {
    case "classic":
      return t.menuBarUsageGaugeClassic;
    case "ring":
      return t.menuBarUsageGaugeRing;
    case "border":
      return t.menuBarUsageGaugeBorder;
  }
}

/** Material presets style the shell; only explicit light/dark override Windows' app theme. */
const windowTheme = (theme: Appearance) =>
  theme === "light" || theme === "dark" ? theme : null;

function sectionTitle(t: Texts, section: SectionId): string {
  switch (section) {
    case "home":
      return t.home;
    case "appearance":
      return t.appearance;
    case "dock":
      return t.dock;
    case "windows":
      return t.windows;
    case "menubar":
      return t.menuBar;
    case "island":
      return t.island;
    case "care":
      return t.care;
    case "ai":
      return t.ai;
    case "search":
      return t.search;
    case "system":
      return t.system;
  }
}

interface NavItemProps {
  section: SectionId;
  active: boolean;
  onSelect: () => void;
  children: string;
}

function NavItem({ section, active, onSelect, children }: NavItemProps) {
  return (
    <button
      type="button"
      className="nav-item"
      aria-current={active ? "page" : undefined}
      onClick={onSelect}
    >
      <SectionIcon section={section} />
      {children}
    </button>
  );
}
