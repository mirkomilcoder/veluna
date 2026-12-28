import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { memo, useCallback, useEffect, useLayoutEffect, useReducer, useRef, useState } from "react";
import { type BuddyChat, type Config, loadConfig, logError, pickFolder, saveConfig } from "../config";
import { type Texts, resolveLanguage, textsFor } from "../i18n";
import { Markdown } from "./markdown";
import { type Mood, Robot } from "./Robot";
import { type Ask, type Message, type Told, change, start } from "./state";

interface Opened {
  lines: { role: "user" | "assistant"; text: string }[];
  files: string[];
  folder: string;
  busy: boolean;
  claude: boolean;
  codex: boolean;
  api: boolean;
}

const NAMES: Record<BuddyChat, string> = { claude: "Claude", codex: "Codex", api: "API" };
const fileName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

export function Chat() {
  const [state, act] = useReducer(change, start);
  const [config, setConfig] = useState<Config | null>(null);
  const [opened, setOpened] = useState<Opened | null>(null);
  const [draft, setDraft] = useState("");
  const [files, setFiles] = useState<string[]>([]);
  const [dropping, setDropping] = useState(false);
  const [glad, setGlad] = useState(false);
  const page = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  /** Follows the answer down, until the user scrolls up to read. */
  const follow = useRef(true);
  const language = resolveLanguage(config?.language ?? "auto", navigator.language);
  const t = textsFor(language);
  const who = config?.buddyChat ?? "claude";

  const addFiles = useCallback((added: string[]) => {
    if (added.length > 0) setFiles((now) => [...now, ...added.filter((file) => !now.includes(file))].slice(0, 8));
    field.current?.focus();
  }, []);

  const read = useCallback(async () => {
    const [settings, chat] = await Promise.all([loadConfig(), invoke<Opened>("chat_open")]);
    setConfig(settings);
    setOpened(chat);
    addFiles(chat.files);
    return chat;
  }, [addFiles]);

  useEffect(() => {
    let alive = true;
    const told = listen<Told>("chat", ({ payload }) => {
      act(payload);
      if (payload.type === "done") {
        setGlad(true);
        window.setTimeout(() => alive && setGlad(false), 2600);
      }
    });
    const fed = listen<string[]>("chat-files", ({ payload }) => addFiles(payload));
    const dropped = getCurrentWebviewWindow().onDragDropEvent(({ payload }) => {
      setDropping(payload.type === "enter" || payload.type === "over");
      if (payload.type === "drop") addFiles(payload.paths);
    });
    read().then((chat) => alive && act({ type: "load", lines: chat.lines, busy: chat.busy }))
      .catch(logError("chat"));
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.isComposing) void getCurrentWebviewWindow().close();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      alive = false;
      window.removeEventListener("keydown", onKey);
      for (const stop of [told, fed, dropped]) stop.then((unlisten) => unlisten()).catch(() => { });
    };
  }, [addFiles, read]);

  useEffect(() => { document.documentElement.lang = language; document.documentElement.dir = language === "ar" || language === "fa" ? "rtl" : "ltr"; }, [language]);
  useLayoutEffect(() => {
    if (follow.current && page.current) page.current.scrollTop = page.current.scrollHeight;
  }, [state]);
  useLayoutEffect(() => {
    if (!field.current) return;
    field.current.style.height = "0";
    field.current.style.height = `${Math.min(field.current.scrollHeight, 132)}px`;
  }, [draft]);

  const send = useCallback((text = draft) => {
    const words = text.trim();
    if (state.busy || (!words && files.length === 0)) return;
    follow.current = true;
    act({ type: "sent", text: [words, ...files.map((file) => `📎 ${fileName(file)}`)].filter(Boolean).join("\n") });
    setDraft("");
    setFiles([]);
    invoke("chat_send", { text: words, files }).catch((error) =>
      act({ type: "failed", problem: "other", detail: String(error) }));
  }, [draft, files, state.busy]);

  const answer = useCallback((ask: Ask, reply: "Allow" | "Always" | "Deny") => {
    act({ type: "settled", id: ask.id });
    invoke("chat_answer", { id: ask.id, answer: reply }).catch(logError("chat answer"));
    field.current?.focus();
  }, []);

  const fresh = useCallback(() => {
    invoke("chat_new").then(() => act({ type: "load", lines: [], busy: false })).catch(logError("new chat"));
    field.current?.focus();
  }, []);

  const turnTo = useCallback((buddyChat: BuddyChat) => {
    if (state.busy) return;
    setConfig((now) => now && { ...now, buddyChat });
    saveConfig({ buddyChat }).then(read).catch(logError("chat with"));
  }, [read, state.busy]);

  const settings = useCallback(() => void invoke("chat_settings").catch(logError("chat settings")), []);
  const chooseFolder = useCallback(() => {
    pickFolder(opened?.folder ?? null).then(async (folder) => {
      if (!folder) return;
      await invoke("chat_folder", { folder });
      await read();
    }).catch(logError("chat folder"));
  }, [opened?.folder, read]);

  const mood: Mood = state.asks.length > 0 ? "asking" : state.busy ? "thinking"
    : state.messages.at(-1)?.failed ? "sorry" : glad ? "happy" : "calm";

  return (
    <main className="chat" data-dropping={dropping || undefined}>
      <header data-tauri-drag-region>
        <Robot mood={mood} size={30} />
        <div className="with" role="radiogroup" aria-label={t.buddyChat}>
          {(["claude", "codex", "api"] as const).map((one) => (
            <button key={one} type="button" role="radio" aria-checked={who === one} disabled={state.busy}
              data-off={(opened && !opened[one]) || undefined} onClick={() => turnTo(one)}>{NAMES[one]}</button>
          ))}
        </div>
        <Button label={t.chatNew} path="M12 6v12M6 12h12" onClick={fresh} />
        <Button label={t.chatSettings} onClick={settings}
          path="M5 8h8m4 0h2M5 16h2m4 0h8M15 6v4M9 14v4" />
        <Button label={t.close} path="m7 7 10 10M17 7 7 17" onClick={() => void getCurrentWebviewWindow().close()} />
      </header>

      <div className="page" ref={page} onScroll={({ currentTarget: at }) => {
        follow.current = at.scrollHeight - at.scrollTop - at.clientHeight < 40;
      }}>
        {state.messages.length === 0 ? (
          <div className="hello">
            <Robot mood="happy" size={104} />
            <h1>{t.chatHello}</h1>
          </div>
        ) : state.messages.map((message, at) => (
          <Bubble key={at} message={message} t={t} who={who}
            typing={state.busy && at === state.messages.length - 1} onSettings={settings} />
        ))}
      </div>

      {state.asks[0] ? <Request ask={state.asks[0]} name={NAMES[who]} t={t} onAnswer={answer} /> : null}

      <footer>
        {files.length > 0 ? (
          <div className="files">
            {files.map((file) => (
              <button key={file} type="button" title={file}
                onClick={() => setFiles((now) => now.filter((one) => one !== file))}>
                <span>{fileName(file)}</span><i aria-hidden="true">×</i>
              </button>
            ))}
          </div>
        ) : null}
        <div className="composer">
          <textarea ref={field} value={draft} autoFocus rows={1} placeholder={t.chatPlaceholder}
            aria-label={t.chatPlaceholder} onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
                event.preventDefault();
                send();
              }
            }} />
          {state.busy ? (
            <button type="button" className="go" aria-label={t.chatStop} title={t.chatStop}
              onClick={() => void invoke("chat_stop").catch(logError("chat stop"))}>
              <svg viewBox="0 0 24 24" aria-hidden="true"><rect x="7.5" y="7.5" width="9" height="9" rx="2" fill="currentColor" /></svg>
            </button>
          ) : (
            <button type="button" className="go" aria-label={t.chatSend} title={t.chatSend}
              disabled={!draft.trim() && files.length === 0} onClick={() => send()}>
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 18.5V6m-5.5 5L12 5.5 17.5 11" /></svg>
            </button>
          )}
        </div>
        {who !== "api" && opened ? (
          <button type="button" className="folder" title={`${t.chatFolder}: ${opened.folder}`} disabled={state.busy} onClick={chooseFolder}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7.5a2 2 0 0 1 2-2h3.4l2 2.2H18a2 2 0 0 1 2 2v6.8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z" /></svg>
            <span>{fileName(opened.folder)}</span>
          </button>
        ) : null}
      </footer>
    </main>
  );
}

function Button({ label, path, onClick }: { label: string; path: string; onClick: () => void }) {
  return (
    <button type="button" className="tool" aria-label={label} title={label} onClick={onClick}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d={path} /></svg>
    </button>
  );
}

const Bubble = memo(function Bubble({ message, t, who, typing, onSettings }: {
  message: Message; t: Texts; who: BuddyChat; typing: boolean; onSettings: () => void;
}) {
  if (message.role === "user") return <div className="mine">{message.parts.map((part) => part.text)}</div>;
  const { failed } = message;
  return (
    <div className="theirs">
      {message.parts.map((part, at) => part.kind === "text"
        ? <Markdown key={at} text={part.text} copy={t.diagnosticsCopy} copied={t.chatCopied} />
        : <div key={at} className="step" title={part.text}><b>{part.name}</b><span>{part.text}</span></div>)}
      {typing ? <div className="typing" aria-hidden="true"><i /><i /><i /></div> : null}
      {failed ? (
        <div className="failed" role="alert">
          <p>{explain(failed.problem, t, who)}</p>
          {failed.detail && ["other", "key", "network"].includes(failed.problem) ? <small>{failed.detail}</small> : null}
          {["setup", "key", "unsafe"].includes(failed.problem)
            ? <button type="button" onClick={onSettings}>{t.chatSettings}</button> : null}
        </div>
      ) : null}
    </div>
  );
});

function explain(problem: NonNullable<Message["failed"]>["problem"], t: Texts, who: BuddyChat): string {
  switch (problem) {
    case "missing": return t.chatMissing.replace("{name}", who === "codex" ? "Codex" : "Claude Code");
    case "signIn": return t.chatSignIn.replace("{command}", who === "codex" ? "codex login" : "claude");
    case "setup": return t.chatSetup;
    case "key": return t.chatKey;
    case "unsafe": return t.chatUnsafe;
    case "network": return t.chatNetwork;
    default: return t.chatFailed;
  }
}

function Request({ ask, name, t, onAnswer }: {
  ask: Ask; name: string; t: Texts; onAnswer: (ask: Ask, reply: "Allow" | "Always" | "Deny") => void;
}) {
  return (
    <section className="ask" role="alertdialog" aria-label={t.chatAsks.replace("{name}", name)} key={ask.id}>
      <h2>{t.chatAsks.replace("{name}", name)}<span>{ask.tool}</span></h2>
      {ask.reason ? <p>{ask.reason}</p> : null}
      {ask.detail ? <pre>{ask.detail}</pre> : null}
      <div>
        <button type="button" className="allow" onClick={() => onAnswer(ask, "Allow")}>{t.chatAllow}</button>
        {ask.always ? <button type="button" onClick={() => onAnswer(ask, "Always")}>{t.chatAlways}</button> : null}
        <button type="button" onClick={() => onAnswer(ask, "Deny")}>{t.chatDeny}</button>
      </div>
    </section>
  );
}
