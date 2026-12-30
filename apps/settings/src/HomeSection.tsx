import { type CSSProperties, useState } from "react";
import { Card, Row, Slider, Toggle, VisualChoices } from "./controls";
import { ICON_SIZE, WALLPAPER_WORLDS, type Config, type Performance, type WallpaperWorld } from "./config";
import { SettingIcon } from "./visuals";
import type { Texts } from "./i18n";
import { STILLS } from "./LivingWallpapers";
import { DockItemPreview } from "./visuals";

/** The worlds offered here; the rest are one click further. */
const FIRST: readonly WallpaperWorld[] = ["day", "evening", "ocean", "violet", "silver"];
/** How far the wave reaches on the stage's dock, in resting icons. */
const REACH = 2.4;
/** The stage is a third of a screen; its dock is drawn larger, to be seen. */
const STAGE = 0.62;

/** The desktop as it will be: what is changed below changes here at once. */
function Stage({ config, wallpaper, title }: { config: Config; wallpaper: string; title: string }) {
  const [at, setAt] = useState<number | null>(null);
  const rest = config.iconSize * STAGE;
  const most = Math.max(1, config.magnifiedSize / config.iconSize);
  const glass = Boolean(config.iconTiles) && config.iconTileStyle === "glass";
  const items = ["start-logo", config.explorerIcon === "native" ? "explorer" : "finder", "downloads", "trash"] as const;
  const large = (index: number) => {
    if (at === null || !config.magnification) return 1;
    const far = Math.abs(index + 0.5 - at) / REACH;
    return far >= 1 ? 1 : 1 + (most - 1) * (0.5 + 0.5 * Math.cos(Math.PI * far));
  };
  return <div className="stage" style={{ backgroundImage: `url("${wallpaper}")` }} role="img" aria-label={title}>
    <span className="stage-bar" aria-hidden="true">
      <span className="stage-pill"><DockItemPreview item="start-logo" /><b>Veluna</b></span>
      <span className="stage-island" />
      <span className="stage-pill"><i /><i /><i /><b>12:30</b></span>
    </span>
    <span className="stage-dock" aria-hidden="true"
      onPointerMove={(event) => {
        const box = event.currentTarget.getBoundingClientRect();
        setAt((event.clientX - box.left) / box.width * items.length);
      }}
      onPointerLeave={() => setAt(null)}>
      {items.map((item, index) => <span className="stage-icon" key={item}
        style={{ "--side": `${(rest * large(index)).toFixed(1)}px` } as CSSProperties}>
        <DockItemPreview item={item} glass={glass} />
      </span>)}
    </span>
  </div>;
}

/** One effect more at each step: none, a soft one, all. */
function PerformancePreview({ kind }: { kind: Performance }) {
  return <span className="gauge" data-kind={kind}><i /><i /><i /></span>;
}

/** What most people change, on one page; everything else has its own. */
export function HomeSection({ config, texts: t, wallpaper, onChange, onAllWallpapers }: {
  config: Config;
  texts: Texts;
  /** Windows' own picture, once it has been read. */
  wallpaper: string | null;
  onChange: (patch: Partial<Config>) => void;
  onAllWallpapers: () => void;
}) {
  const world = config.liveWallpaperWorld ?? "day";
  const shown = config.liveWallpaper ? STILLS[world] : wallpaper ?? STILLS.evening;
  const worlds = config.liveWallpaper && !FIRST.includes(world) ? [...FIRST.slice(0, 4), world] : FIRST;
  return <>
    <Stage config={config} wallpaper={shown} title={t.home} />
    <div className="worlds">
      {worlds.map((id) => {
        const name = t.wallpaperWorlds[WALLPAPER_WORLDS.indexOf(id)];
        return <button type="button" className="world" key={id} title={name}
          aria-label={t.wallpaperApplyLabel.replace("{name}", name)}
          aria-pressed={Boolean(config.liveWallpaper) && world === id}
          onClick={() => onChange({ liveWallpaper: true, liveWallpaperWorld: id })}>
          <img src={STILLS[id]} width={480} height={270} decoding="async" alt="" />
        </button>;
      })}
      <button type="button" className="world world-all" onClick={onAllWallpapers}>{t.homeAll}</button>
    </div>
    <Card>
      <Row icon={<SettingIcon name="indicators" />} label={`${t.dock}: ${t.size}`}>
        <Slider label={t.size} value={config.iconSize} min={ICON_SIZE.min} max={ICON_SIZE.max} onChange={(iconSize) => onChange({ iconSize })} />
      </Row>
      <Row icon={<SettingIcon name="magnification" />} label={t.magnification} hint={t.magnificationHint}>
        <Toggle label={t.magnification} checked={config.magnification} onChange={(magnification) => onChange({ magnification })} />
      </Row>
      <Row icon={<SettingIcon name="start" />} label={t.homeWinKey} hint={t.homeWinKeyHint}>
        <Toggle label={t.homeWinKey} checked={config.search.enabled && config.search.style !== "spotlight"}
          onChange={(on) => onChange({ search: { ...config.search, ...(on ? { enabled: true, style: "both" } : { style: "spotlight" }) } })} />
      </Row>
    </Card>
    <Card>
      <VisualChoices<Performance> label={t.performance} columns={3} value={config.performance ?? "auto"}
        options={([["light", t.performanceLight], ["auto", t.performanceAuto], ["full", t.performanceFull]] as const)
          .map(([value, label]) => ({ value, label, preview: <PerformancePreview kind={value} /> }))}
        onChange={(performance) => onChange({ performance })} />
      <p className="card-note row-hint">{t.performanceHint}</p>
    </Card>
  </>;
}
