import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { renderToStaticMarkup } from "react-dom/server";
import { createElement } from "react";
import { transformWithEsbuild } from "vite";

const load = async (name) => {
  const file = fileURLToPath(new URL(`../src/chat/${name}`, import.meta.url));
  const { code } = await transformWithEsbuild(readFileSync(file, "utf8"), file, { format: "cjs", jsx: "automatic" });
  const module = { exports: {} };
  new Function("require", "module", "exports", code)(createRequire(file), module, module.exports);
  return module.exports;
};
const { change, start } = await load("state.ts");
const { Markdown, parse, plain } = await load("markdown.tsx");
const play = (...events) => events.reduce(change, start);
const show = (text) => renderToStaticMarkup(createElement(Markdown, { text, copy: "Copy", copied: "Copied" }));

test("words, tools and paragraphs make up one answer", () => {
  const state = play({ type: "sent", text: "Fix it" }, { type: "break" }, { type: "text", text: "Let me " }, { type: "text", text: "look." },
    { type: "tool", name: "Bash", detail: "npm test" }, { type: "break" }, { type: "text", text: "Done." }, { type: "done" });
  assert.equal(state.busy, false);
  assert.deepEqual(state.messages[1].parts, [
    { kind: "text", text: "Let me look." }, { kind: "tool", name: "Bash", text: "npm test" }, { kind: "text", text: "Done." },
  ]);
});

test("a request goes once it is settled, and all of them once the answer ends", () => {
  const ask = (id) => ({ type: "ask", id, tool: "Bash", detail: "x", reason: "", always: false });
  assert.deepEqual(play({ type: "sent", text: "a" }, ask("1"), ask("2"), ask("1"), { type: "settled", id: "2" }).asks.map(({ id }) => id), ["1"]);
  assert.deepEqual(play({ type: "sent", text: "a" }, ask("1"), { type: "done" }).asks, []);
});

test("a failure keeps what came before it, and an empty answer leaves no bubble", () => {
  const failed = play({ type: "sent", text: "a" }, { type: "text", text: "Half" }, { type: "failed", problem: "network", detail: "" });
  assert.equal(failed.messages[1].parts[0].text, "Half");
  assert.equal(failed.messages[1].failed.problem, "network");
  assert.equal(play({ type: "sent", text: "a" }, { type: "done" }).messages.length, 1);
});

test("an answer is never HTML of its own, and its links open nothing", () => {
  const html = show("<img src=x onerror=alert(1)> [here](javascript:alert(1)) **<b>x</b>**");
  assert.doesNotMatch(html, /<img|<a |href|<b>/);
  assert.match(html, /javascript:alert\(1/);
});

test("code still being written is already code, and every text comes to an end", () => {
  assert.deepEqual(parse("Look:\n```rust\nlet a = 1;"), [
    { kind: "text", text: "Look:" }, { kind: "code", language: "rust", text: "let a = 1;" },
  ]);
  assert.deepEqual(parse("3. a\n4. b\n\n| x | y |\n|---|---|\n| 1 | 2 |"), [
    { kind: "list", ordered: true, start: 3, items: ["a", "b"] }, { kind: "table", rows: [["x", "y"], ["1", "2"]] },
  ]);
  for (const text of ["> a\nb", "- a\n1. b", "#", "|", "- ", "  - a", "**", "`", "a\n- b\nc", "```", "1. a\nb\n2. c", "* * *", "\n\n"]) {
    assert.ok(Array.isArray(parse(text)), text);
    show(text);
  }
});

test("an answer goes into another app as words, not marks", () => {
  assert.equal(plain("## Salom\n**Ertaga** `10:00` da, [xarita](https://x.y).\n\n- bir\n- *ikki*\n\n```\nlet a = \"**\";\n```"),
    "Salom\n\nErtaga 10:00 da, xarita (https://x.y).\n\n• bir\n• ikki\n\nlet a = \"**\";");
  for (const text of ["2 * 3 * 4", "", "a_b_c", "**"]) assert.equal(plain(text), text);
});
