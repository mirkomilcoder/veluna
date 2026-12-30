import { useEffect, useRef, useState } from "react";
import { Card } from "./controls";
import { addOwnWallpaper, applyOwnWallpaper, loadOwnWallpapers, loadOwnWallpaperPreview, loadOwnWallpaperSelection, logError } from "./config";

interface OwnWallpaperTexts {
  ownWallpapers: string;
  ownWallpapersHint: string;
  ownWallpaperAdd: string;
  menuBarIconImages: string;
  wallpaperApplyLabel: string;
  wallpaperApplying: string;
  wallpaperApplyError: string;
}

/** Previews already read, kept while Settings is open. A null one failed. */
const previewCache = new Map<string, string | null>();

/** The pictures in the Veluna folder of the user's Pictures. */
export function OwnWallpapers({ texts, living = false, selectionRevision, onApplied }: {
  texts: OwnWallpaperTexts;
  /** A living wallpaper covers the picture: none of these is the one seen. */
  living?: boolean;
  /** Changes when a wallpaper is applied anywhere in Settings. */
  selectionRevision: number;
  onApplied: (preview: string | null, chosen: boolean) => void;
}) {
  const [names, setNames] = useState<string[]>([]);
  const [previews, setPreviews] = useState<Record<string, string | null>>(() => Object.fromEntries(previewCache));
  const [picture, setSelected] = useState<string | null>(null);
  const selected = living ? null : picture;
  const [pending, setPending] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [failed, setFailed] = useState(false);
  const busy = useRef(false);
  const read = useRef(0);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  useEffect(() => {
    // Files may have changed in Explorer: read again on entry and focus only.
    const refresh = () => {
      if (busy.current) return;
      const current = ++read.current;
      const fresh = () => mounted.current && read.current === current;
      loadOwnWallpapers().then((list) => { if (fresh()) setNames(list); }).catch(logError("own wallpapers"));
      loadOwnWallpaperSelection().then((name) => { if (fresh()) setSelected(name); }).catch(logError("own wallpaper selection"));
    };
    refresh();
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [selectionRevision]);

  const readPreview = async (name: string) => {
    if (!previewCache.has(name)) previewCache.set(name, await loadOwnWallpaperPreview(name).catch(() => null));
    const preview = previewCache.get(name) ?? null;
    if (mounted.current) setPreviews((all) => (name in all ? all : { ...all, [name]: preview }));
    return preview;
  };

  // One after another: decoding large photos together would stall Settings.
  useEffect(() => {
    let alive = true;
    void (async () => {
      for (const name of names) {
        if (!alive) return;
        await readPreview(name);
      }
    })();
    return () => { alive = false; };
  }, [names]);

  const apply = async (name: string) => {
    setPending(name);
    await applyOwnWallpaper(name);
    if (mounted.current) setSelected(name);
    onApplied(await readPreview(name), true);
  };

  const run = async (action: () => Promise<void>) => {
    if (busy.current) return;
    busy.current = true;
    read.current += 1;
    setFailed(false);
    try {
      await action();
    } catch (error) {
      logError("own wallpaper")(error);
      if (mounted.current) setFailed(true);
    } finally {
      busy.current = false;
      if (mounted.current) { setPending(null); setAdding(false); }
    }
  };

  const add = () => run(async () => {
    setAdding(true);
    const name = await addOwnWallpaper(texts.menuBarIconImages);
    if (!name) return;
    const list = await loadOwnWallpapers();
    if (mounted.current) setNames(list.includes(name) ? list : [...list, name]);
    await apply(name);
  });

  const disabled = pending !== null || adding;
  return <Card title={texts.ownWallpapers}>
    <p className="card-note row-hint">{texts.ownWallpapersHint}</p>
    <div className="wallpaper-grid">
      <button type="button" className="wallpaper-choice wallpaper-add" disabled={disabled} onClick={add}>
        <span className="wallpaper-image">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
          <span>{texts.ownWallpaperAdd}</span>
        </span>
      </button>
      {names.map((name) => {
        const title = name.replace(/\.[^.]+$/, "");
        const preview = previews[name];
        return <button type="button" className="wallpaper-choice" key={name} title={title}
          aria-label={texts.wallpaperApplyLabel.replace("{name}", () => title)}
          aria-pressed={selected === name} aria-busy={pending === name || undefined}
          disabled={disabled} onClick={() => run(() => apply(name))}>
          <span className="wallpaper-image">
            {preview ? <img src={preview} decoding="async" alt="" /> : null}
            {pending === name ? <span className="wallpaper-pending" aria-hidden="true" /> : null}
            {selected === name ? <span className="wallpaper-check" aria-hidden="true">
              <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2"><path d="m4 8 2.5 2.5L12 5" /></svg>
            </span> : null}
            <span className="wallpaper-name" aria-hidden="true">{title}</span>
          </span>
        </button>;
      })}
    </div>
    {pending !== null || failed ? <p className="wallpaper-status" role={failed ? "alert" : "status"}>
      {failed ? texts.wallpaperApplyError : texts.wallpaperApplying}
    </p> : null}
  </Card>;
}
