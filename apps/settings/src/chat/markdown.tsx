import { type ReactNode, useState } from "react";

/** What an AI writes: paragraphs, headings, lists, quotes, code. Everything
 * becomes elements, never HTML, so an answer cannot put anything else in the
 * window; links show where they lead and open nothing. */
export type Block =
  | { kind: "text" | "quote"; text: string }
  | { kind: "heading"; level: number; text: string }
  | { kind: "list"; ordered: boolean; start: number; items: string[] }
  | { kind: "code"; language: string; text: string }
  | { kind: "table"; rows: string[][] }
  | { kind: "rule" };

const ITEM = /^(\s*)(?:[-*+]|(\d+)[.)])\s+(.*)$/;
const cells = (line: string) => line.trim().replace(/^\||\|$/g, "").split("|").map((cell) => cell.trim());

export function parse(source: string): Block[] {
  const lines = source.replaceAll("\r\n", "\n").split("\n");
  const blocks: Block[] = [];
  let at = 0;
  while (at < lines.length) {
    const line = lines[at];
    const fence = /^\s*(`{3,}|~{3,})\s*([\w+#.-]*)/.exec(line);
    if (fence) {
      const body: string[] = [];
      at += 1;
      // One still being written has no end yet.
      while (at < lines.length && !lines[at].trim().startsWith(fence[1])) body.push(lines[at++]);
      at += 1;
      blocks.push({ kind: "code", language: fence[2], text: body.join("\n") });
      continue;
    }
    if (!line.trim()) { at += 1; continue; }
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    if (heading) {
      blocks.push({ kind: "heading", level: heading[1].length, text: heading[2] });
      at += 1;
      continue;
    }
    if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) { blocks.push({ kind: "rule" }); at += 1; continue; }
    if (line.includes("|") && /^\s*\|?[\s:|-]+\|[\s:|-]*$/.test(lines[at + 1] ?? "")) {
      const rows = [cells(line)];
      at += 2;
      while (at < lines.length && lines[at].includes("|")) rows.push(cells(lines[at++]));
      blocks.push({ kind: "table", rows });
      continue;
    }
    const item = ITEM.exec(line);
    if (item) {
      const ordered = item[2] !== undefined;
      const items: string[] = [];
      for (let next = ITEM.exec(lines[at]); at < lines.length; next = ITEM.exec(lines[at] ?? "")) {
        if (next && (next[1].length > 1 || (next[2] !== undefined) === ordered)) items.push(next[3]);
        else if (!next && lines[at].trim() && /^\s{2,}/.test(lines[at])) items[items.length - 1] += `\n${lines[at].trim()}`;
        else break;
        at += 1;
      }
      blocks.push({ kind: "list", ordered, start: Number(item[2] ?? 1), items });
      continue;
    }
    const quote = line.startsWith(">");
    const body: string[] = [];
    while (at < lines.length && lines[at].trim() && lines[at].startsWith(">") === quote
      && !/^\s*(`{3,}|~{3,}|#{1,6}\s)/.test(lines[at]) && (body.length === 0 || !ITEM.test(lines[at]))) {
      body.push(quote ? lines[at].replace(/^>\s?/, "") : lines[at]);
      at += 1;
    }
    blocks.push({ kind: quote ? "quote" : "text", text: body.join("\n") });
  }
  return blocks;
}

const INLINE = /(`+)(.+?)\1(?!`)|\*\*(.+?)\*\*|__(.+?)__|\*([^*\s][^*]*?)\*|~~(.+?)~~|\[([^\]]+)\]\(([^)\s]+)[^)]*\)/s;

export function inline(text: string): ReactNode[] {
  const parts: ReactNode[] = [];
  let rest = text;
  while (rest) {
    const found = INLINE.exec(rest);
    if (!found) { parts.push(rest); break; }
    if (found.index > 0) parts.push(rest.slice(0, found.index));
    const key = parts.length;
    const [whole, , code, bold, bold2, italic, struck, label, link] = found;
    if (code !== undefined) parts.push(<code key={key}>{code.trim() || code}</code>);
    else if (bold ?? bold2) parts.push(<strong key={key}>{inline(bold ?? bold2)}</strong>);
    else if (italic) parts.push(<em key={key}>{inline(italic)}</em>);
    else if (struck) parts.push(<s key={key}>{inline(struck)}</s>);
    else parts.push(<span key={key} className="link" title={link}>{label === link ? label : <>{inline(label)} <small>{link}</small></>}</span>);
    rest = rest.slice(found.index + whole.length);
  }
  return parts;
}

/** The answer as it goes into another app: its words, without the marks. */
export function plain(source: string): string {
  const words = (text: string): string => {
    const found = INLINE.exec(text);
    if (!found) return text;
    const [whole, , code, bold, bold2, italic, struck, label, link] = found;
    const said = code !== undefined ? code.trim() || code
      : label !== undefined ? (label === link ? label : `${words(label)} (${link})`)
        : words(bold ?? bold2 ?? italic ?? struck ?? "");
    return text.slice(0, found.index) + said + words(text.slice(found.index + whole.length));
  };
  return parse(source).map((block) => {
    switch (block.kind) {
      case "code": return block.text;
      case "rule": return "";
      case "table": return block.rows.map((row) => row.map(words).join("\t")).join("\n");
      case "list": return block.items.map((item, at) => `${block.ordered ? `${block.start + at}.` : "•"} ${words(item)}`).join("\n");
      default: return words(block.text);
    }
  }).filter(Boolean).join("\n\n");
}

function Code({ language, text, copy, copied }: { language: string; text: string; copy: string; copied: string }) {
  const [done, setDone] = useState(false);
  return (
    <figure className="code">
      <figcaption>
        <span>{language}</span>
        <button type="button" onClick={() => void navigator.clipboard.writeText(text).then(() => {
          setDone(true);
          window.setTimeout(() => setDone(false), 1400);
        })}>{done ? copied : copy}</button>
      </figcaption>
      <pre>{text}</pre>
    </figure>
  );
}

export function Markdown({ text, copy, copied }: { text: string; copy: string; copied: string }) {
  return <>{parse(text).map((block, key) => {
    switch (block.kind) {
      case "code": return <Code key={key} language={block.language} text={block.text} copy={copy} copied={copied} />;
      case "heading": return <h3 key={key} data-level={block.level}>{inline(block.text)}</h3>;
      case "rule": return <hr key={key} />;
      case "quote": return <blockquote key={key}>{inline(block.text)}</blockquote>;
      case "table": return (
        <div key={key} className="table"><table><tbody>{block.rows.map((row, n) => (
          <tr key={n}>{row.map((cell, m) => n === 0 ? <th key={m}>{inline(cell)}</th> : <td key={m}>{inline(cell)}</td>)}</tr>
        ))}</tbody></table></div>
      );
      case "list": {
        const items = block.items.map((item, n) => <li key={n}>{inline(item)}</li>);
        return block.ordered ? <ol key={key} start={block.start}>{items}</ol> : <ul key={key}>{items}</ul>;
      }
      default: return <p key={key}>{inline(block.text)}</p>;
    }
  })}</>;
}
