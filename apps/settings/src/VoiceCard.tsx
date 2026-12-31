import { useEffect, useRef, useState } from "react";
import { type Config, logError, voiceDo, type VoiceState, voiceState } from "./config";
import { Card, Row, Segmented, SubRow, Toggle } from "./controls";
import type { Texts } from "./i18n";

const NOTHING: VoiceState = { light: false, strong: false, taught: false, lightPart: 0, strongPart: 0 };

/** How Veluna hears: which recognizer, its name, and the voice it knows. */
export function VoiceCard({ config, t, gemini, onChange, reload }: {
  /** Google's service is connected: it can hear, too. */
  gemini: boolean;
  config: Config; t: Texts; onChange: (patch: Partial<Config>) => void; reload: () => Promise<void>;
}) {
  const [state, setState] = useState<VoiceState | null>(null);
  /** What comes now: its part grew since the last look. */
  const [coming, setComing] = useState<{ light?: boolean; strong?: boolean }>({});
  const last = useRef<VoiceState | null>(null);
  const still = useRef(0);
  useEffect(() => {
    let alive = true;
    let timer = 0;
    const look = () => {
      voiceState().then((read) => {
        const now = read ?? NOTHING;
        if (!alive) return;
        const before = last.current;
        const light = !now.light && !!before && now.lightPart > before.lightPart;
        const strong = !now.strong && !!before && now.strongPart > before.strongPart;
        still.current = light || strong ? 0 : still.current + 1;
        if (light || strong || still.current > 6) setComing({ light, strong });
        // The island has chosen for the user: what it learned or fetched is on.
        if (before && (now.strong !== before.strong || now.taught !== before.taught)) void reload();
        last.current = now;
        setState(now);
      }).catch(logError("voice")).finally(() => { if (alive) timer = window.setTimeout(look, 1000); });
    };
    look();
    return () => { alive = false; window.clearTimeout(timer); };
  }, [reload]);

  const { light, strong, taught, lightPart, strongPart } = state ?? NOTHING;
  const ask = (what: Parameters<typeof voiceDo>[0]) => void voiceDo(what).catch(logError("voice"));
  const cloudOn = gemini && (config.voiceCloud ?? false);
  const strongOn = !cloudOn && strong && (config.voiceStrong ?? false);
  const lightOn = !cloudOn && !strongOn;
  const fetched = (part: number) => <span className="value" role="progressbar" aria-valuenow={Math.floor(part * 100)}>{Math.floor(part * 100)}%</span>;
  if (!state) return null;
  return (
    <Card title={t.voice}>
      <Row label={t.voiceLight} hint={t.voiceLightHint}>
        {!light ? coming.light ? fetched(lightPart) : (
          <button type="button" className="push" onClick={() => { setComing({ ...coming, light: true }); still.current = 0; ask("fetch"); }}>{t.voiceGet}</button>
        ) : lightOn ? <span className="value">{t.voiceUsed}</span> : (
          <button type="button" className="push" onClick={() => onChange({ voiceStrong: false, voiceCloud: false })}>{t.voiceUse}</button>
        )}
      </Row>
      <Row label={t.voiceStrong} hint={t.voiceStrongHint}>
        {!strong ? coming.strong ? fetched(strongPart) : (
          <button type="button" className="push" disabled={!light} onClick={() => { setComing({ ...coming, strong: true }); still.current = 0; ask("fetchStrong"); }}>{t.voiceGet}</button>
        ) : strongOn ? <span className="value">{t.voiceUsed}</span> : (
          <button type="button" className="push" onClick={() => onChange({ voiceStrong: true, voiceCloud: false })}>{t.voiceUse}</button>
        )}
      </Row>
      <Row label={t.voiceCloud} hint={gemini ? t.voiceCloudHint : t.voiceCloudNeeds}>
        {cloudOn ? <span className="value">{t.voiceUsed}</span> : (
          <button type="button" className="push" disabled={!light || !gemini} onClick={() => onChange({ voiceCloud: true })}>{t.voiceUse}</button>
        )}
      </Row>
      <Row label={t.voiceWake} hint={t.voiceWakeHint}>
        <Toggle label={t.voiceWake} checked={taught && (config.voiceWake ?? false)} disabled={!light}
          onChange={(voiceWake) => voiceWake && !taught ? ask("teach") : onChange({ voiceWake })} />
      </Row>
      <SubRow label={t.voiceTeach} hint={t.voiceTeachHint} open={light}>
        <button type="button" className="push" onClick={() => ask("teach")}>{t.voiceTeachNow}</button>
      </SubRow>
      <SubRow label={t.voiceOwner} hint={t.voiceOwnerHint} open={light && taught}>
        <Toggle label={t.voiceOwner} checked={config.voiceOwner ?? true} onChange={(voiceOwner) => onChange({ voiceOwner })} />
      </SubRow>
      <SubRow label={t.voiceFollow} hint={t.voiceFollowHint} open={light}>
        <Toggle label={t.voiceFollow} checked={config.voiceFollow ?? true} onChange={(voiceFollow) => onChange({ voiceFollow })} />
      </SubRow>
      <SubRow label={t.voiceNewChat} open={light}>
        <Segmented<"new" | "old"> label={t.voiceNewChat} value={config.voiceNewChat ?? true ? "new" : "old"}
          options={[{ value: "new", label: t.voiceNewChatNew }, { value: "old", label: t.voiceNewChatOld }]}
          onChange={(which) => onChange({ voiceNewChat: which === "new" })} />
      </SubRow>
      <SubRow label={t.voiceTry} open={light}>
        <button type="button" className="push" onClick={() => ask("listen")}>{t.voiceTryNow}</button>
      </SubRow>
      <p className="card-note row-hint">{cloudOn ? t.voiceNoteCloud : t.voiceNote}</p>
    </Card>
  );
}
