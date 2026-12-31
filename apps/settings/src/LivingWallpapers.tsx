import { Card, Row, Toggle } from "./controls";
import { WALLPAPER_WORLDS, type WallpaperWorld } from "./config";
import day from "./assets/wallpapers/silk-day.jpg";
import dawn from "./assets/wallpapers/silk-dawn.jpg";
import noon from "./assets/wallpapers/silk-noon.jpg";
import dusk from "./assets/wallpapers/silk-dusk.jpg";
import evening from "./assets/wallpapers/silk-evening.jpg";
import night from "./assets/wallpapers/silk-night.jpg";
import ocean from "./assets/wallpapers/silk-ocean.jpg";
import emerald from "./assets/wallpapers/silk-emerald.jpg";
import violet from "./assets/wallpapers/silk-violet.jpg";
import silver from "./assets/wallpapers/silk-silver.jpg";
import rest from "./assets/wallpapers/silk-rest.jpg";

/** A small still of each living wallpaper. */
export const STILLS: Record<WallpaperWorld, string> = { day, dawn, noon, dusk, evening, night, ocean, emerald, violet, silver, rest };

interface LivingWallpaperTexts {
  wallpaperLiving: string;
  wallpaperLivingHint: string;
  wallpaperApplyLabel: string;
  glassFolders: string;
  glassFoldersHint: string;
  /** In the order of `WALLPAPER_WORLDS`. */
  wallpaperWorlds: readonly string[];
}

/** The wallpapers that move, chosen like any other: a click puts one behind
 * the icons, and a click on a picture below takes it away again. */
export function LivingWallpapers({ texts, value, onChoose, folders, onFolders }: {
  texts: LivingWallpaperTexts;
  /** `null` while the wallpaper is a picture. */
  value: WallpaperWorld | null;
  onChoose: (world: WallpaperWorld) => void;
  folders: boolean;
  onFolders: (on: boolean) => void;
}) {
  return <Card title={texts.wallpaperLiving}>
    <p className="card-note row-hint">{texts.wallpaperLivingHint}</p>
    <div className="wallpaper-grid">
      {WALLPAPER_WORLDS.map((world, index) => {
        const name = texts.wallpaperWorlds[index];
        return <button type="button" className="wallpaper-choice living" key={world}
          data-world={world} title={name}
          aria-label={texts.wallpaperApplyLabel.replace("{name}", name)}
          aria-pressed={value === world} onClick={() => onChoose(world)}>
          <span className="wallpaper-image">
            <img src={STILLS[world]} width={480} height={270} loading="lazy" decoding="async" alt="" />
            {value === world ? <span className="wallpaper-check" aria-hidden="true">
              <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2"><path d="m4 8 2.5 2.5L12 5" /></svg>
            </span> : null}
            <span className="wallpaper-name" aria-hidden="true">{name}</span>
          </span>
        </button>;
      })}
    </div>
    {value ? <Row label={texts.glassFolders} hint={texts.glassFoldersHint}>
      <Toggle label={texts.glassFolders} checked={folders} onChange={onFolders} />
    </Row> : null}
  </Card>;
}
