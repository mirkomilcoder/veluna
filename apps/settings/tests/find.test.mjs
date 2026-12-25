import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { transformWithEsbuild } from "vite";

const source = fileURLToPath(new URL("../src/", import.meta.url));
const { code } = await transformWithEsbuild(readFileSync(`${source}find.tsx`, "utf8"), "find.tsx", { format: "cjs", jsx: "automatic" });
const module = { exports: {} };
new Function("require", "module", "exports", code)(() => ({}), module, module.exports);
const { NAMES, findSettings } = module.exports;
const text = (language) => JSON.parse(readFileSync(`${source}i18n/${language}.json`, "utf8"));

test("every name the search knows is a label the pages show", () => {
  const pages = readdirSync(source).filter((name) => name.endsWith(".tsx") && name !== "find.tsx")
    .map((name) => readFileSync(source + name, "utf8")).join("\n");
  for (const key of Object.values(NAMES).flat()) {
    assert.ok(text("en")[key], key);
    assert.match(pages, new RegExp(String.raw`(label|title)=\{[^}]*\b(t|texts)\.${key}\b`), key);
  }
});

test("a setting is found by any part of its name, whatever its apostrophes and accents", () => {
  const uz = text("uz");
  for (const typed of [uz.explorerIcon, uz.explorerIcon.toUpperCase(), uz.explorerIcon.replace(/[‘’ʻʼ]/g, "'")]) {
    assert.ok(findSettings(uz, typed).some((found) => found.section === "dock" && found.name === uz.explorerIcon), typed);
  }
  assert.deepEqual(findSettings(uz, "   "), []);
  assert.deepEqual(findSettings(uz, "zzzz qqqq"), []);
  const fr = text("fr");
  assert.equal(findSettings(fr, "theme")[0].name, fr.theme);
});
