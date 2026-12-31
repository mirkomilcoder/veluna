import { useEffect, useState } from "react";
import { type BuddySize, type Config, chatPrograms, logError } from "./config";
import { Card, Fold, Row, Segmented, SubRow, Toggle } from "./controls";
import { SettingIcon } from "./visuals";
import { Robot } from "./chat/Robot";
import type { Texts } from "./i18n";

export function BuddySection({ config, t, onChange }: {
  config: Config; t: Texts; onChange: (patch: Partial<Config>) => void;
}) {
  // All that puts it on the desktop is one switch here.
  const out = config.mascot && (config.mascotAlwaysVisible ?? true) && (config.buddy ?? true);
  const [found, setFound] = useState<[boolean, boolean] | null>(null);
  useEffect(() => {
    let alive = true;
    chatPrograms().then((programs) => { if (alive) setFound(programs); }).catch(logError("chat programs"));
    return () => { alive = false; };
  }, []);
  const hint = (at: 0 | 1, text: string) => found && !found[at] ? `${t.buddyMissing}. ${text}` : text;
  return (
    <>
      <Card>
        <div className="buddy-hero">
          <Robot mood={out ? "happy" : "calm"} size={92} />
          <p>{t.buddyHint}</p>
        </div>
        <Row icon={<SettingIcon name="mascot" />} label={t.buddy}>
          <Toggle label={t.buddy} checked={out}
            onChange={(buddy) => onChange(buddy ? { buddy, mascot: true, mascotAlwaysVisible: true } : { buddy })} />
        </Row>
        <SubRow label={t.size} open={out}>
          <Segmented<BuddySize> label={t.size} value={config.buddySize ?? "medium"}
            options={[{ value: "small", label: t.small }, { value: "medium", label: t.dockDensityNormal }, { value: "large", label: t.large }]}
            onChange={(buddySize) => onChange({ buddySize })} />
        </SubRow>
        <SubRow label={t.buddyWeight} hint={t.buddyWeightHint} open={out}>
          <Toggle label={t.buddyWeight} checked={config.buddyWeight ?? true} onChange={(buddyWeight) => onChange({ buddyWeight })} />
        </SubRow>
      </Card>
      <Fold title={t.buddyConnect} about={["Claude Code", "Codex"]}>
        <Row label="Claude Code" hint={hint(0, t.buddyClaudeHint)}>
          <Toggle label="Claude Code" checked={config.buddyClaude ?? false} onChange={(buddyClaude) => onChange({ buddyClaude })} />
        </Row>
        <Row label="Codex" hint={hint(1, t.buddyCodexHint)}>
          <Toggle label="Codex" checked={config.buddyCodex ?? false} onChange={(buddyCodex) => onChange({ buddyCodex })} />
        </Row>
      </Fold>
      <Fold title={t.buddyHelps} about={[t.buddyFocusGuard, t.buddyCleanLinks, t.buddyWelcomeBack]}>
        <Row label={t.buddyFocusGuard} hint={t.buddyFocusGuardHint}>
          <Toggle label={t.buddyFocusGuard} checked={config.buddyFocusGuard ?? true} onChange={(buddyFocusGuard) => onChange({ buddyFocusGuard })} />
        </Row>
        <Row label={t.buddyCleanLinks} hint={t.buddyCleanLinksHint}>
          <Toggle label={t.buddyCleanLinks} checked={config.buddyCleanLinks ?? true} onChange={(buddyCleanLinks) => onChange({ buddyCleanLinks })} />
        </Row>
        <Row label={t.buddyWelcomeBack} hint={t.buddyWelcomeBackHint}>
          <Toggle label={t.buddyWelcomeBack} checked={config.buddyWelcomeBack ?? true} onChange={(buddyWelcomeBack) => onChange({ buddyWelcomeBack })} />
        </Row>
      </Fold>
    </>
  );
}
