/** What the chat shows, and how each word from the program changes it. */
export type Problem = "missing" | "signIn" | "setup" | "key" | "unsafe" | "network" | "other";
export type Part = { kind: "text"; text: string } | { kind: "tool"; name: string; text: string };
export interface Message {
  role: "user" | "assistant";
  parts: Part[];
  failed?: { problem: Problem; detail: string };
}
export interface Ask { id: string; tool: string; detail: string; reason: string; always: boolean }

/** Mirrors `Told` of src-tauri/src/chat.rs. */
export type Told =
  | { type: "text"; text: string }
  | { type: "break" }
  | { type: "tool"; name: string; detail: string }
  | ({ type: "ask" } & Ask)
  | { type: "settled"; id: string }
  | { type: "failed"; problem: Problem; detail: string }
  | { type: "done" };
type Own =
  | { type: "load"; lines: { role: "user" | "assistant"; text: string }[]; busy: boolean }
  | { type: "sent"; text: string };

export interface State { messages: Message[]; asks: Ask[]; busy: boolean }
export const start: State = { messages: [], asks: [], busy: false };

export function change(state: State, event: Told | Own): State {
  /** The answer being written is always the last message. */
  const written = (edit: (parts: Part[]) => Part[]): State => {
    const last = state.messages.at(-1);
    return last?.role === "assistant"
      ? { ...state, messages: [...state.messages.slice(0, -1), { ...last, parts: edit(last.parts) }] }
      : { ...state, messages: [...state.messages, { role: "assistant", parts: edit([]) }] };
  };
  switch (event.type) {
    case "load": {
      const messages: Message[] = event.lines.map(({ role, text }) => ({ role, parts: [{ kind: "text", text }] }));
      if (event.busy) messages.push({ role: "assistant", parts: [] });
      return { messages, asks: [], busy: event.busy };
    }
    case "sent":
      return {
        busy: true,
        asks: [],
        messages: [...state.messages, { role: "user", parts: [{ kind: "text", text: event.text }] }, { role: "assistant", parts: [] }],
      };
    case "text":
      return written((parts) => {
        const last = parts.at(-1);
        return last?.kind === "text"
          ? [...parts.slice(0, -1), { kind: "text", text: last.text + event.text }]
          : [...parts, { kind: "text", text: event.text }];
      });
    case "break":
      return written((parts) => {
        const last = parts.at(-1);
        return last?.kind === "text" && last.text ? [...parts, { kind: "text", text: "" }] : parts;
      });
    case "tool":
      return written((parts) => [...parts, { kind: "tool", name: event.name, text: event.detail }]);
    case "ask": {
      const { type: _, ...ask } = event;
      return { ...state, asks: [...state.asks.filter(({ id }) => id !== ask.id), ask] };
    }
    case "settled":
      return { ...state, asks: state.asks.filter(({ id }) => id !== event.id) };
    case "failed": {
      const { messages } = written((parts) => parts);
      return {
        busy: false,
        asks: [],
        messages: messages.map((message, at) => at === messages.length - 1
          ? { ...message, failed: { problem: event.problem, detail: event.detail } } : message),
      };
    }
    case "done":
      return { ...state, busy: false, asks: [], messages: state.messages.filter((message) => message.role === "user" || message.parts.length > 0 || message.failed) };
  }
}
