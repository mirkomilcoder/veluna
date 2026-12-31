import { useCallback, useEffect, useId, useState } from "react";
import { type ApiFormat, chatConnect, chatFreeKey, chatModels, type Config, hasChatKey, logError, setChatKey, voiceDo } from "./config";
import { Card, Fold, Row, Segmented, Select, Toggle } from "./controls";
import type { Texts } from "./i18n";
import { VoiceCard } from "./VoiceCard";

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

/** Everything about Veluna's mind on one page: whether it has one, whose, and what it may do. */
export function AiSection({ config, t, onChat, onChange, flush, reload }: {
  onChat: () => void;
  config: Config; t: Texts; onChange: (patch: Partial<Config>) => void; flush: () => Promise<boolean>; reload: () => Promise<void>;
}) {
  const [keyed, setKeyed] = useState<boolean | null>(null);
  const [key, setKey] = useState("");
  const [state, setState] = useState<{ busy?: boolean; problem?: string }>({});
  const url = config.buddyApiUrl ?? "";
  const local = /^http:\/\/(localhost|127\.0\.0\.1)[:/]/.test(url);
  const service = SERVICES.find((one) => one.url === url)?.name ?? url;
  const ready = Boolean(url && config.buddyApiModel) && (keyed === true || local);
  const look = useCallback(() => {
    void flush().then(hasChatKey).then(setKeyed).catch(logError("chat key"));
  }, [flush]);
  useEffect(look, [look, url]);

  const connect = () => {
    if (!key.trim() || state.busy) return;
    setState({ busy: true });
    flush().then(() => chatConnect(key.trim())).then(reload).then(() => {
      setKey("");
      setState({});
      look();
    }).catch((why) => setState({ problem: why === "network" ? t.chatNetwork : t.chatKey }));
  };
  const on = config.voiceOn ?? false;
  /** Turned on, the island takes over: it fetches what is missing and learns its owner. */
  const turn = (voiceOn: boolean) => {
    onChange({ voiceOn });
    if (voiceOn) void flush().then(() => voiceDo("setup")).catch(logError("voice"));
  };
  return (
    <>
      <section className="ai-hero" data-ready={(on && ready) || undefined}>
        <i className="care-ball" aria-hidden="true" />
        <span>
          <strong>{!on ? t.aiOff : ready ? t.aiReady : t.aiNone}</strong>
          <span>{!on ? t.aiOffHint : ready ? `${service} · ${config.buddyApiModel}` : t.aiNoneHint}</span>
        </span>
        {on && ready ? <button type="button" className="hero-chat" onClick={onChat}>{t.aiTry}</button> : null}
        <Toggle label="Veluna AI" checked={on} onChange={turn} />
      </section>
      {!on ? null : <>
      {ready || keyed === null ? null : (
        <Card title={t.chatConnect}>
          <Row label={`1. ${t.chatConnectKey}`}>
            <button type="button" className="push" onClick={() => void chatFreeKey().catch(logError("free key"))}>{t.chatConnectOpen}</button>
          </Row>
          <Row label={`2. ${t.chatConnectPaste}`}>
            <form className="ai-field" onSubmit={(event) => { event.preventDefault(); connect(); }}>
              <input dir="ltr" className="text-input" type="password" autoComplete="off" spellCheck={false} aria-label={t.chatConnectPaste} value={key} onChange={(event) => setKey(event.target.value)} />
              <button type="submit" className="push" disabled={!key.trim() || state.busy}>{t.chatConnectDo}</button>
            </form>
          </Row>
          {state.problem ? <p className="card-note row-hint" role="alert">{state.problem}</p> : null}
          <p className="card-note row-hint">{t.chatConnectNote}</p>
        </Card>
      )}
      <VoiceCard config={config} t={t} gemini={ready && url.startsWith("https://generativelanguage.googleapis.com/")} onChange={onChange} reload={reload} />
      <Card title={t.aiMay}>
        <Row label={t.buddyHands} hint={t.buddyHandsHint}>
          <Toggle label={t.buddyHands} checked={config.buddyApiHands ?? false} onChange={(buddyApiHands) => onChange({ buddyApiHands })} />
        </Row>
      </Card>
      <Fold title={t.aiOther} about={["OpenAI", "Anthropic", "DeepSeek", "Ollama"]}>
        <OwnApi config={config} t={t} onChange={onChange} flush={flush} onKey={look} />
      </Fold>
      </>}
    </>
  );
}

function OwnApi({ config, t, onChange, flush, onKey }: {
  config: Config; t: Texts; onChange: (patch: Partial<Config>) => void; flush: () => Promise<boolean>; onKey: () => void;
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
      onKey();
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
        <span className="ai-field">
          <input dir="ltr" className="text-input" type="password" autoComplete="off" aria-label={t.buddyApiKey}
            placeholder={saved ? `•••••••• ${t.buddyApiKeySaved}` : "sk-…"} value={key} onChange={(event) => setKey(event.target.value)}
            onKeyDown={(event) => { if (event.key === "Enter" && key) saveKey(); }} />
          <button type="button" className="push" disabled={!url || (!key && !saved)} onClick={saveKey}>
            {!key && saved ? t.shortcutsFolderRemove : t.buddySave}
          </button>
        </span>
      </Row>
      <Row label={t.buddyApiModel}>
        <span className="ai-field">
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
    </>
  );
}
