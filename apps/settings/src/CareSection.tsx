import { useCallback, useEffect, useState } from "react";
import { Card, Row, Segmented, Select, SubRow, Toggle, VisualChoices } from "./controls";
import { type ActivityDay, activityDays, activityForget, askWho, careTry, type Config, type Guardian, logError } from "./config";
import type { Texts } from "./i18n";

const EVERY = [30, 45, 60, 90] as const;
/** Ten in the evening to one at night, in minutes since midnight. */
const NIGHTS = [22 * 60, 23 * 60, 0, 60] as const;
const LIMITS = [30, 60, 120, 180] as const;
const APPS = 6;

/** The day this moment belongs to: before five it is still the evening before. */
const today = () => {
  const now = new Date(Date.now() - 5 * 3_600_000);
  return Math.floor(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) / 86_400_000);
};

/** Uzbek is not among the languages every browser engine can count in. */
const UZ = { hour: "soat", minute: "daq", days: ["Yak", "Du", "Se", "Chor", "Pay", "Ju", "Sha"] };

function lasting(minutes: number, language: string) {
  const unit = (value: number, name: "hour" | "minute") =>
    language === "uz" ? `${value} ${UZ[name]}`
      : new Intl.NumberFormat(language, { style: "unit", unit: name, unitDisplay: "short" }).format(value);
  const hours = Math.floor(minutes / 60);
  return [hours ? unit(hours, "hour") : "", minutes % 60 || !hours ? unit(minutes % 60, "minute") : ""].filter(Boolean).join(" ");
}

/** The island as each choice makes it: asleep, speaking, and with the screen dimmed under it. */
function ModePreview({ mode }: { mode: Guardian }) {
  return <span className="care-mode" data-mode={mode}><i className="care-ball" /><i className="care-line" /></span>;
}

export function CareSection({ config, t, language, onChange }: {
  config: Config;
  t: Texts;
  language: string;
  onChange: (patch: Partial<Config>) => void;
}) {
  const mode = config.guardian ?? "off";
  const [asks, setAsks] = useState(false);
  const [days, setDays] = useState<ActivityDay[]>([]);
  const read = useCallback(() => { activityDays().then(setDays).catch(logError("activity")); }, []);
  useEffect(() => {
    read();
    const again = setInterval(read, 60_000);
    return () => clearInterval(again);
  }, [read]);

  const choose = (next: Guardian) => {
    setAsks(false);
    if (next === mode) return;
    if (next === "full") {
      setAsks(true);
      return;
    }
    if (mode !== "full") {
      onChange({ guardian: next });
      return;
    }
    // What was firmly asked for is not taken back in passing.
    askWho(t.careWho).then((yes) => { if (yes !== false) onChange({ guardian: next }); }).catch(logError("care"));
  };
  const agree = () => {
    askWho(t.careWho).then((yes) => {
      if (yes === false) return;
      setAsks(false);
      onChange({ guardian: "full" });
    }).catch(logError("care"));
  };

  const now = today();
  const week = Array.from({ length: 7 }, (_, index) => {
    const day = now - 6 + index;
    return days.find((own) => own.day === day) ?? { day, minutes: 0, night: 0, pauses: 0, apps: {} };
  });
  const most = Math.max(60, ...week.map((day) => day.minutes));
  const used = new Map<string, { name: string; minutes: number }>();
  for (const day of week) for (const [id, app] of Object.entries(day.apps)) {
    used.set(id, { name: app.name, minutes: (used.get(id)?.minutes ?? 0) + app.minutes });
  }
  const limits = config.guardianLimits ?? {};
  for (const id of Object.keys(limits)) if (!used.has(id)) used.set(id, { name: id.split("\\").at(-1) ?? id, minutes: 0 });
  const apps = [...used].sort(([a, x], [b, y]) => Number(b in limits) - Number(a in limits) || y.minutes - x.minutes).slice(0, APPS);
  const weekday = (day: number) => {
    const date = new Date(day * 86_400_000);
    return language === "uz" ? UZ.days[date.getUTCDay()] : date.toLocaleDateString(language, { weekday: "short", timeZone: "UTC" });
  };
  const nights = week.reduce((sum, day) => sum + day.night, 0);
  const said = { off: t.careOffHint, on: t.careOnHint, full: t.careFullHint }[mode];
  const clock = (at: number) => `${String(Math.floor(at / 60)).padStart(2, "0")}:${String(at % 60).padStart(2, "0")}`;

  return (
    <>
      <section className="care-today" aria-label={t.careToday}>
        <div className="care-now">
          <i className="care-ball" aria-hidden="true" />
          <span>{t.careToday}</span>
          <strong>{lasting(week[6].minutes, language)}</strong>
        </div>
        <div>
        <ol className="care-week" aria-label={t.careWeek}>
          {week.map((day) => (
            <li key={day.day} aria-label={`${weekday(day.day)}: ${lasting(day.minutes, language)}`} title={lasting(day.minutes, language)} data-now={day.day === now || undefined}>
              <span className="care-bar"><i style={{ height: `${(day.minutes / most) * 100}%` }}><b style={{ height: `${day.minutes ? (day.night / day.minutes) * 100 : 0}%` }} /></i></span>
              <span aria-hidden="true">{weekday(day.day)}</span>
            </li>
          ))}
        </ol>
        <p className="care-legend">{t.careWeek}{nights ? <span>{t.careNightPart.replace("{time}", lasting(nights, language))}</span> : null}</p>
        </div>
      </section>
      <Card>
        <VisualChoices<Guardian> label={t.careMode} columns={3} value={asks ? "full" : mode}
          options={([["off", t.careOff], ["on", t.careOn], ["full", t.careFull]] as const)
            .map(([value, label]) => ({ value, label, preview: <ModePreview mode={value} /> }))}
          onChange={choose} />
        {asks ? null : <p className="card-note row-hint">{said}</p>}
        {asks ? (
          <div className="care-ask" role="alertdialog" aria-label={t.careAsk}>
            <strong>{t.careAsk}</strong>
            <p>{t.careAskLine}</p>
            <span>
              <button type="button" className="push" onClick={() => setAsks(false)}>{t.careAskNo}</button>
              <button type="button" className="push care-yes" onClick={agree}>{t.careAskYes}</button>
            </span>
          </div>
        ) : null}
        <SubRow label={t.careTry} hint={t.careTryHint} open={mode !== "off"}>
          <button type="button" className="push" onClick={() => void careTry().catch(logError("care"))}>{t.careTryNow}</button>
        </SubRow>
        <SubRow label={t.careEvery} open={mode !== "off"}>
          <Segmented<string> label={t.careEvery} value={String(config.guardianEvery ?? 60)}
            options={EVERY.map((minutes) => ({ value: String(minutes), label: lasting(minutes, language) }))}
            onChange={(minutes) => onChange({ guardianEvery: Number(minutes) })} />
        </SubRow>
        <SubRow label={t.careNight} open={mode !== "off"}>
          <Segmented<string> label={t.careNight} value={String(config.guardianNight === undefined ? 23 * 60 : config.guardianNight)}
            options={[...NIGHTS.map((at) => ({ value: String(at), label: clock(at) })), { value: "null", label: t.careNever }]}
            onChange={(at) => onChange({ guardianNight: at === "null" ? null : Number(at) })} />
        </SubRow>
      </Card>
      {mode !== "off" ? (
        <Card title={t.careApps}>
          {apps.length ? apps.map(([id, app]) => (
            <Row key={id} label={app.name} hint={app.minutes ? `${t.careWeek}: ${lasting(app.minutes, language)}` : undefined}>
              <Select<string> label={`${t.careApps}: ${app.name}`} value={String(limits[id] ?? 0)}
                options={[{ value: "0", label: t.careNoLimit }, ...LIMITS.map((minutes) => ({ value: String(minutes), label: lasting(minutes, language) }))]}
                onChange={(value) => {
                  const next = { ...limits };
                  if (value === "0") delete next[id]; else next[id] = Number(value);
                  onChange({ guardianLimits: next });
                }} />
            </Row>
          )) : <p className="card-note row-hint">{t.careEmpty}</p>}
          <p className="card-note row-hint">{t.careAppsHint}</p>
        </Card>
      ) : null}
      <Card title={t.careHabits}>
        <Row label={t.careLeaving} hint={t.careLeavingHint}>
          <Toggle label={t.careLeaving} checked={config.noticeLeaving ?? false} onChange={(noticeLeaving) => onChange({ noticeLeaving })} />
        </Row>
        <Row label={t.careReopen} hint={t.careReopenHint}>
          <Toggle label={t.careReopen} checked={config.reopen ?? true} onChange={(reopen) => onChange({ reopen })} />
        </Row>
      </Card>
      <p className="care-private">
        {t.carePrivate}
        {days.length ? <button type="button" onClick={() => { activityForget().then(read).catch(logError("activity")); }}>{t.careForget}</button> : null}
      </p>
    </>
  );
}
