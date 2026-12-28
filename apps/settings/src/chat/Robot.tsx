/** Claude Code's square robot as a sticker, drawn as the buddy itself is. */
export type Mood = "calm" | "happy" | "thinking" | "asking" | "sorry";

const BODY = "M4 2h18v4h2v4h-2v9h-2v-4h-2v4h-2v-4h-6v4H8v-4H6v4H4v-9H2V6h2z";

export function Robot({ mood, size = 28 }: { mood: Mood; size?: number }) {
  return (
    <svg className="robot" data-mood={mood} viewBox="0 0 26 21" width={size} height={size * 21 / 26} aria-hidden="true">
      <path d={BODY} fill="#fff" stroke="#fff" strokeWidth="1.5" strokeLinejoin="round" />
      <path d={BODY} fill="#da7756" />
      <g className="robot-eyes" fill="#120d0c">
        {mood === "happy" ? (
          <path d="m5.8 5.8 2.7 1v1.1L5.8 9V7.9l1.5-.5-1.5-.5zm14.4 0-2.7 1v1.1l2.7 1.1V7.9l-1.5-.5 1.5-.5z" />
        ) : mood === "asking" ? (
          <>
            <path d="M6 5h4v4.4H6zM16 5h4v4.4h-4z" fill="#fff" />
            <path d="M7.1 6.2h2v2.3h-2zM17.1 6.2h2v2.3h-2zM12.1 10.2h1.8V12h-1.8z" />
          </>
        ) : mood === "sorry" ? (
          <path d="m7 7 2-1v3.2H7zm12 0-2-1v3.2h2zM12.1 10.6h1.8v.7h-1.8zm-.8.7h.8v.8h-.8zm2.6 0h.8v.8h-.8z" />
        ) : (
          <>
            <path d="M7 6h2v3.4H7zM17 6h2v3.4h-2z" />
            <path d="M7.3 6.3h.8v.9h-.8zM17.3 6.3h.8v.9h-.8z" fill="#fff" />
          </>
        )}
      </g>
    </svg>
  );
}
