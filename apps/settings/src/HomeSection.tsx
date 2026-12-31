import { Card, Row, Slider, Toggle, VisualChoices } from "./controls";
import { ICON_SIZE, WALLPAPER_WORLDS, type Config, type Performance, type WallpaperWorld } from "./config";
import { SettingIcon } from "./visuals";
import type { Texts } from "./i18n";
import { STILLS } from "./LivingWallpapers";
import { Stage } from "./Stage";

/** The worlds offered here; the rest are one click further. */
const FIRST: readonly WallpaperWorld[] = ["day", "evening", "ocean", "violet", "silver"];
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
    <Stage part="home" config={config} wallpaper={shown} title={t.home} texts={t} />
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
