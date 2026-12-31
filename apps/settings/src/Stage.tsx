import { type CSSProperties, type ReactNode, useEffect, useState } from "react";
import type { Config, WallpaperWorld } from "./config";
import { type Texts, resolveLanguage } from "./i18n";
import { DockItemPreview } from "./visuals";
import { VELUNA_MARK } from "./icons";
import glassDock from "./assets/glass-dock.webp";
import glassFolders from "./assets/glass-folders.webp";

export type StagePart = "home" | "dock" | "menubar" | "island" | "windows" | "search";

/** The rows of `glass-dock.webp`, and its signs from left to right. */
const LOOKS = ["dawn", "noon", "dusk", "evening", "night", "rest", "ocean", "emerald", "violet", "silver"] as const;
const SIGNS = ["veluna", "files", "downloads", "settings", "notes", "calculator", "terminal", "trash"] as const;

/** Which glass a living wallpaper gives now: the day's changes with the hour. */
export function lookOf(world: WallpaperWorld, hour = new Date().getHours()): number {
  if (world === "day") return hour < 5 || hour >= 23 ? 4 : hour < 9 ? 0 : hour < 16 ? 1 : hour < 19 ? 2 : 3;
  return Math.max(0, LOOKS.indexOf(world));
}

/** How far the wave reaches on the stage's dock, in resting icons. */
const REACH = 2.4;
const HOME_SIGNS = [0, 1, 2, 3, 7];

function StageDock({ config, large }: { config: Config; large: boolean }) {
  const [at, setAt] = useState<number | null>(null);
  const upright = large && config.dockPosition !== "bottom";
  const rest = config.iconSize * (large ? upright ? 0.62 : 1 : 0.62);
  const most = Math.max(1, config.magnifiedSize / config.iconSize);
  const glass = Boolean(config.iconTiles) && config.iconTileStyle === "glass";
  const living = glass && config.liveWallpaper;
  const row = lookOf(config.liveWallpaperWorld ?? "day");
  const items: ReactNode[] = living
    ? (large && !upright ? SIGNS.map((_, index) => index) : HOME_SIGNS).map((index) =>
      <span className="glass-sign" style={{ backgroundImage: `url("${glassDock}")`, backgroundPosition: `${index / (SIGNS.length - 1) * 100}% ${row / (LOOKS.length - 1) * 100}%` }} />)
    : (["start-logo", config.explorerIcon === "native" ? "explorer" : "finder", "downloads", "trash"] as const).map((item) =>
      <DockItemPreview item={item} glass={glass} />);
  const large_ = (index: number) => {
    if (at === null || !config.magnification) return 1;
    const far = Math.abs(index + 0.5 - at) / REACH;
    return far >= 1 ? 1 : 1 + (most - 1) * (0.5 + 0.5 * Math.cos(Math.PI * far));
  };
  return <span className="stage-dock" data-edge={large ? config.dockPosition : "bottom"} data-large={large || undefined} aria-hidden="true"
    style={{ "--rest": `${rest}px`, "--space": { compact: 0.06, normal: 0.12, spacious: 0.22 }[config.dockDensity ?? "normal"] } as CSSProperties}
    onPointerMove={(event) => {
      const box = event.currentTarget.getBoundingClientRect();
      setAt((upright ? (event.clientY - box.top) / box.height : (event.clientX - box.left) / box.width) * items.length);
    }}
    onPointerLeave={() => setAt(null)}>
    {items.map((item, index) => <span className="stage-icon" key={index}
      style={{ "--side": `${(rest * large_(index)).toFixed(1)}px` } as CSSProperties}>{item}</span>)}
  </span>;
}

const mark = <svg viewBox="-28 -8 1480 760" width="24" height="13" fill="currentColor" aria-hidden="true">{VELUNA_MARK}</svg>;

const DAYS_UZ = ["Yak", "Du", "Se", "Cho", "Pay", "Ju", "Sha"];
const MONTHS_UZ = ["yan", "fev", "mar", "apr", "may", "iyn", "iyl", "avg", "sen", "okt", "noy", "dek"];

/** The bar as large as it is on the screen. */
function StageBar({ clock, title, language }: { clock: Config["menuBarClockFormat"]; title: string; language: string }) {
  const now = new Date();
  const time = `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
  const day = language === "uz" ? DAYS_UZ[now.getDay()] + (clock === "day" ? "" : `, ${now.getDate()}-${MONTHS_UZ[now.getMonth()]}`)
    : now.toLocaleDateString(language, clock === "day" ? { weekday: "short" } : { weekday: "short", day: "numeric", month: "short" });
  return <span className="bar-real" aria-hidden="true">
    <span className="capsule">{mark}<b>{title}</b></span>
    <span className="capsule capsule-black"><i className="orb" /></span>
    <span className="bar-end">
      <span className="capsule">
        <svg viewBox="0 0 17 17" width="16" height="16"><circle cx="7.2" cy="7.2" r="4.9" /><path d="m11 11 3.8 3.8" /></svg>
        <svg viewBox="0 0 18 17" width="17" height="16"><path d="M1.5 6.3v4.4H4l3.800 3.100V3.200L4 6.300zM11 6.200c1 1.300 1 3.300 0 4.600M13.600 3.800c2.400 2.600 2.400 6.800 0 9.400" /></svg>
        <svg viewBox="0 0 19 14" width="18" height="13"><path d="M4.600 8.500c2.800-2.600 7-2.600 9.800 0M1.500 5.200c4.500-4.300 11.500-4.300 16 0" /><circle cx="9.500" cy="12" r="1" fill="currentColor" /></svg>
        <span className="cell">96</span>
      </span>
      <span className="capsule">{clock === "time" ? null : <span>{day}</span>}<b>{time}</b></span>
    </span>
  </span>;
}

/** What the island is busy with on the stage, one after another. */
const ACTS = ["rest", "music", "volume", "timer", "think"] as const;

function StageIsland({ moves }: { moves: boolean }) {
  const [act, setAct] = useState(1);
  useEffect(() => {
    if (!moves) return;
    const next = window.setInterval(() => { if (!document.hidden) setAct((now) => (now + 1) % ACTS.length); }, 2400);
    return () => window.clearInterval(next);
  }, [moves]);
  const kind = ACTS[act];
  return <button type="button" className="isle" data-act={kind} tabIndex={-1} aria-hidden="true" onClick={() => setAct((now) => (now + 1) % ACTS.length)}>
    <span className="isle-in" key={kind}>
      {kind === "rest" ? <i className="orb" />
        : kind === "music" ? <><i className="cover" /><b>Oy yo‘li</b><span className="bars"><i /><i /><i /><i /><i /></span></>
        : kind === "volume" ? <><svg viewBox="0 0 18 17" width="17" height="16"><path d="M1.500 6.300v4.400H4l3.800 3.100V3.200L4 6.300zM11 6.200c1 1.300 1 3.300 0 4.600" /></svg><span className="level"><i /></span><b>62</b></>
        : kind === "timer" ? <><svg className="ring" viewBox="0 0 26 26" width="22" height="22"><circle cx="13" cy="13" r="11" /><circle cx="13" cy="13" r="11" /></svg><b>24:12</b></>
        : <><i className="orb orb-fast" /><b>Veluna</b></>}
    </span>
  </button>;
}

function StageWindows({ genie, speed }: { genie: boolean; speed: Config["genieSpeed"] }) {
  return <span className="stage-windows" data-genie={genie || undefined} data-speed={speed} aria-hidden="true">
    <span className="mini-window"><i /><i /><i /></span>
    <span className="mini-window mini-front"><i /><i /><i /></span>
    <span className="mini-shelf"><i /><i /><i /></span>
  </span>;
}

function StageSearch({ style, row }: { style: Config["search"]["style"]; row: number }) {
  return <span className="stage-search" data-style={style} aria-hidden="true">
    <span className="stage-query"><i className="orb" /><span>ve</span><i className="caret" /></span>
    {style === "spotlight" ? <span className="stage-found"><i /><i /></span>
      : <span className="stage-grid">{SIGNS.map((sign, index) => <span className="glass-sign" key={sign}
        style={{ backgroundImage: `url("${glassDock}")`, backgroundPosition: `${index / (SIGNS.length - 1) * 100}% ${row / (LOOKS.length - 1) * 100}%` }} />)}</span>}
  </span>;
}

/** The desktop as it will be: what is changed below changes here at once.
 * Each page shows its own part of it, close up. */
export function Stage({ config, wallpaper, title, part, texts: t, moves = true }: {
  config: Config; wallpaper: string; title: string; part: StagePart; texts: Texts; moves?: boolean;
}) {
  const row = lookOf(config.liveWallpaperWorld ?? "day");
  return <div className="stage" data-part={part} role="img" aria-label={title}>
    <span className="stage-wall" style={{ backgroundImage: `url("${wallpaper}")` }} />
    {part === "home" ? <>
      <span className="stage-bar" aria-hidden="true">
        <span className="capsule">{mark}<b>Veluna</b></span>
        <span className="capsule capsule-black"><i className="orb" /></span>
        <span className="capsule"><span className="cell">96</span><b>12:30</b></span>
      </span>
      {config.glassFolders && config.liveWallpaper ? <span className="stage-folders" aria-hidden="true">
        {[0, 1].map((folder) => <i key={folder} style={{ backgroundImage: `url("${glassFolders}")`, backgroundPosition: `${row / (LOOKS.length - 1) * 100}% 0` }} />)}
      </span> : null}
      <StageDock config={config} large={false} />
    </> : part === "dock" ? <StageDock config={config} large />
      : part === "menubar" ? (config.menuBar ? <StageBar clock={config.menuBarClockFormat} title={t.menuBarFiles} language={resolveLanguage(config.language, navigator.language)} /> : null)
      : part === "island" ? (config.menuBar && (config.menuBarIsland ?? true) ? <StageIsland moves={moves} /> : null)
      : part === "windows" ? <StageWindows genie={config.genie} speed={config.genieSpeed} />
      : <StageSearch style={config.search.style} row={row} />}
  </div>;
}
