import { useCallback, useEffect, useId, useState } from "react";
import { type ApiFormat, type BuddyChat, type BuddySize, type Config, chatModels, chatPrograms, hasChatKey, logError, setChatKey } from "./config";
import { Card, Fold, Row, Segmented, Select, SubRow, Toggle } from "./controls";
import { SettingIcon } from "./visuals";
import { Robot } from "./chat/Robot";
import type { Texts } from "./i18n";

/** Services by their public addresses; any other can be typed. */
const SERVICES: readonly { name: string; url: string; format: ApiFormat }[] = [
  { name: "Anthropic", url: "https://api.anthropic.com", format: "anthropic" },
  { name: "OpenAI", url: "https://api.openai.com/v1", format: "openai" },
  { name: "Google Gemini", url: "https://generativelanguage.googleapis.com/v1beta/openai", format: "openai" },
  { name: "OpenRouter", url: "https://openrouter.ai/api/v1", format: "openai" },
  { name: "DeepSeek", url: "https://api.deepseek.com/v1", format: "openai" },
  { name: "Groq", url: "https://api.groq.com/openai/v1", format: "openai" },
  { name: "Ollama", url: "http://localhost:11434/v1", format: "openai" },
  { name: "LM Studio", url: "http://localhost:1234/v1", format: "openai" },
];

export function BuddySection({ config, t, onChange, flush }: {
  config: Config; t: Texts; onChange: (patch: Partial<Config>) => void; flush: () => Promise<boolean>;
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
      <Card>
        <Row label={t.buddyChat} hint={t.buddyChatHint} stacked>
          <Segmented<BuddyChat> label={t.buddyChat} value={config.buddyChat ?? "claude"}
            options={[{ value: "claude", label: "Claude" }, { value: "codex", label: "Codex" }, { value: "api", label: t.buddyApiOwn }]}
            onChange={(buddyChat) => onChange({ buddyChat })} />
        </Row>
        {config.buddyChat === "api" ? <OwnApi config={config} t={t} onChange={onChange} flush={flush} /> : null}
      </Card>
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

function OwnApi({ config, t, onChange, flush }: {
  config: Config; t: Texts; onChange: (patch: Partial<Config>) => void; flush: () => Promise<boolean>;
}) {
  const url = config.buddyApiUrl ?? "";
  const service = SERVICES.find((one) => one.url === url);
  const [address, setAddress] = useState(url);
  const [model, setModel] = useState(config.buddyApiModel ?? "");
  const [key, setKey] = useState("");
  const [saved, setSaved] = useState(false);
  const [models, setModels] = useState<string[]>([]);
  const [status, setStatus] = useState<{ looking?: boolean; problem?: string }>({});
  const list = useId();
  useEffect(() => setAddress(url), [url]);
  useEffect(() => setModel(config.buddyApiModel ?? ""), [config.buddyApiModel]);
  // A key belongs to one address: another one starts without it.
  const readKey = useCallback(() => {
    void flush().then(hasChatKey).then(setSaved).catch(logError("chat key"));
  }, [flush]);
  useEffect(() => { setModels([]); setStatus({}); readKey(); }, [url, readKey]);

  const saveKey = () => {
    void flush().then(() => setChatKey(key)).then(() => {
      setKey("");
      setStatus({});
      readKey();
    }).catch((error) => setStatus({ problem: String(error) }));
  };
  const look = () => {
    setStatus({ looking: true });
    void flush().then(chatModels).then((names) => {
      setModels(names);
      setStatus({});
      if (!model && names[0]) onChange({ buddyApiModel: names[0] });
    }).catch((error: { problem?: string; detail?: string }) => setStatus({
      problem: error.problem === "key" ? t.chatKey : error.problem === "network" ? t.chatNetwork
        : error.problem === "unsafe" ? t.chatUnsafe : error.problem === "setup" ? t.chatSetup : `${t.chatFailed} ${error.detail ?? ""}`,
    }));
  };
  return (
    <>
      <Row label={t.buddyApiService}>
        <Select label={t.buddyApiService} value={service?.name ?? "other"}
          options={[...SERVICES.map(({ name }) => ({ value: name, label: name })), { value: "other", label: t.buddyApiOther }]}
          onChange={(name) => {
            const next = SERVICES.find((one) => one.name === name);
            onChange(next ? { buddyApiUrl: next.url, buddyApiFormat: next.format, buddyApiModel: "" } : { buddyApiUrl: "", buddyApiModel: "" });
          }} />
      </Row>
      {service ? null : (
        <>
          <Row label={t.buddyApiUrl}>
            <input dir="ltr" className="text-input" type="url" spellCheck={false} aria-label={t.buddyApiUrl} placeholder="https://…/v1" value={address}
              onChange={(event) => setAddress(event.target.value)} onBlur={() => address.trim() !== url && onChange({ buddyApiUrl: address.trim() })} />
          </Row>
          <Row label={t.buddyApiFormat}>
            <Segmented<ApiFormat> label={t.buddyApiFormat} value={config.buddyApiFormat ?? "openai"}
              options={[{ value: "openai", label: "OpenAI" }, { value: "anthropic", label: "Anthropic" }]}
              onChange={(buddyApiFormat) => onChange({ buddyApiFormat })} />
          </Row>
        </>
      )}
      <Row label={t.buddyApiKey} hint={t.buddyApiKeyHint}>
        <span className="buddy-field">
          <input dir="ltr" className="text-input" type="password" autoComplete="off" aria-label={t.buddyApiKey}
            placeholder={saved ? `•••••••• ${t.buddyApiKeySaved}` : "sk-…"} value={key} onChange={(event) => setKey(event.target.value)}
            onKeyDown={(event) => { if (event.key === "Enter" && key) saveKey(); }} />
          <button type="button" className="push" disabled={!url || (!key && !saved)} onClick={saveKey}>
            {!key && saved ? t.shortcutsFolderRemove : t.buddySave}
          </button>
        </span>
      </Row>
      <Row label={t.buddyApiModel}>
        <span className="buddy-field">
          <input dir="ltr" className="text-input" list={list} spellCheck={false} aria-label={t.buddyApiModel} value={model}
            onChange={(event) => {
              setModel(event.target.value);
              if (models.includes(event.target.value)) onChange({ buddyApiModel: event.target.value });
            }}
            onBlur={() => model.trim() !== (config.buddyApiModel ?? "") && onChange({ buddyApiModel: model.trim() })} />
          <datalist id={list}>{models.map((name) => <option key={name} value={name} />)}</datalist>
          <button type="button" className="push" disabled={!url || status.looking} onClick={look}>{t.buddyApiModels}</button>
        </span>
      </Row>
      {status.problem ? <p className="card-note row-hint" role="alert">{status.problem}</p> : null}
      <Row label={t.buddyHands} hint={t.buddyHandsHint}>
        <Toggle label={t.buddyHands} checked={config.buddyApiHands ?? false} onChange={(buddyApiHands) => onChange({ buddyApiHands })} />
      </Row>
    </>
  );
}
