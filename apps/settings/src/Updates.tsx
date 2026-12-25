import { useCallback, useEffect, useState } from "react";
import { type UpdateStatus, askUpdate, logError, updateStatus } from "./config";
import { Row } from "./controls";
import type { Texts } from "./i18n";
import { SettingIcon } from "./visuals";

/** While the dock looks, its answer is a second or two away. */
const LOOKING_MS = 700;
const IDLE_MS = 20_000;

/**
 * What the dock last found about a newer version. The dock does the looking,
 * the download and the signature check; this window only reads what it noted.
 */
function useUpdate() {
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  const [problem, setProblem] = useState(false);
  const read = useCallback(() => updateStatus().then(setStatus).catch(logError("update status")), []);
  const looking = status?.state === "looking";
  useEffect(() => {
    void read();
    const timer = window.setInterval(() => { if (!document.hidden) void read(); }, looking ? LOOKING_MS : IDLE_MS);
    window.addEventListener("focus", read);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", read);
    };
  }, [read, looking]);
  const ask = useCallback((install: boolean) => {
    setProblem(false);
    askUpdate(install).then(read).catch((error) => {
      setProblem(true);
      logError("update")(error);
    });
  }, [read]);
  return { status, problem, ask };
}

/** Above the author, on every page, for as long as a newer version waits. */
export function UpdateTile({ t }: { t: Texts }) {
  const { status, problem, ask } = useUpdate();
  if (status?.state !== "ready") return null;
  return (
    <section className="update-tile" role="status">
      <div>
        <strong>{t.updateArrived}</strong>
        <p>{problem ? t.updateNoDock : t.updateReady.replace("{version}", status.version)}</p>
      </div>
      <button type="button" className="push push-primary" onClick={() => ask(true)}>{t.updateInstall}</button>
    </section>
  );
}

/** The same news with its details, and a look on demand. */
export function UpdateRow({ t, locale }: { t: Texts; locale: string }) {
  const { status, problem, ask } = useUpdate();
  const state = status?.state;
  const ready = state === "ready";
  const looked = status?.checkedAt
    ? new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" }).format(status.checkedAt * 1000)
    : null;
  const label = ready ? `${t.updateArrived}: ${status!.version}`
    : state === "looking" ? t.updateLooking
    : state === "failed" ? t.updateFailed
    : state === "newest" ? t.updateNewest : t.updateNow;
  const hint = problem ? t.updateNoDock
    : ready ? t.updateInstallHint
    : looked && state !== "looking" ? t.updateLastLook.replace("{time}", looked) : undefined;
  return (
    <Row icon={state === "looking" ? <span className="update-spinner" /> : <SettingIcon name="updates" />} label={label} hint={hint}>
      <div className="push-group">
        <button type="button" className="push" disabled={state === "looking"} onClick={() => ask(false)}>{t.updateNow}</button>
        {ready ? (
          <button type="button" className="push push-primary" onClick={() => ask(true)}>{t.updateInstall}</button>
        ) : null}
      </div>
    </Row>
  );
}
