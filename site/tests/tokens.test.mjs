import assert from "node:assert/strict";
import { globSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { test } from "node:test";
import { __unstable__loadDesignSystem as load } from "@tailwindcss/node";

// Colors, sizes and radii have one home, styles/tokens.css.
const loose = [
  [/(?<!href=["'])#[0-9a-f]{3,8}\b(?=["'\])};])/gi, "a color"],
  [/\b(?:rgba?|hsla?|oklch)\(/g, "a color"],
  [/[\w-]+-\[(?:[^\]\s]*[^\]\s\w.])?-?[\d.]+(?:px|r?em|[sld]?v[wh]|m?s|deg)(?![a-z])[^\]\s]*\]/g, "a measure"],
  [/\bstyle=[^>]*?\b\d+(?:px|rem|em)\b/g, "a measure"],
  [/(?<![\w-])(?:z|duration|delay)-\d+\b/g, "a layer or a time without a name"],
  [/(?<![\w-])(?:text-(?:xs|sm|base|lg|\dxl|xl)|leading-|tracking-)/g, "a type size: use type-*"],
];
const files = globSync("src/{components,layouts,pages}/**/*.{astro,tsx}");
/** Names other classes refer to. They make no CSS. */
const marks = /^(?:peer|group)(?:\/|$)/;

test("components take their values from the tokens", () => {
  const found = [];
  // The theme-color of the layout can only be a color, so it is left out.
  for (const file of files.filter((f) => !f.startsWith("src/layouts/"))) {
    readFileSync(file, "utf8")
      .split("\n")
      .forEach((line, i) => {
        for (const [pattern, what] of loose)
          for (const [text] of line.matchAll(pattern)) found.push(`${file}:${i + 1}: ${text} is ${what}`);
      });
  }
  assert.deepEqual(found, []);
});

// Tailwind says nothing about a class it doesn't know, such as a color of its own palette, which is
// off here. A text is taken for classes when it is in a `class`, or when half of it already is.
test("every class exists", async () => {
  const tailwind = await load(readFileSync("src/styles/global.css", "utf8"), { base: resolve("src/styles") });
  const exists = (name) => marks.test(name) || tailwind.candidatesToCss([name])[0] !== null;
  const found = [];
  for (const file of files) {
    for (const [, attribute, , text] of readFileSync(file, "utf8").matchAll(/(\bclass(?:Name)?=)?(["`])((?:(?!\2)[^\n])*)\2/g)) {
      const names = text.split(/\s+/).filter(Boolean);
      const unknown = names.filter((name) => !exists(name));
      if (unknown.length && (attribute || unknown.length <= names.length / 2)) found.push(`${file}: ${unknown.join(", ")}`);
    }
  }
  assert.deepEqual(found, []);
});

// Tailwind has an `inline-*` for sizes too. A token named like one of these gives the class both meanings.
test("no token changes the size of what is inline", async () => {
  const tailwind = await load(readFileSync("src/styles/global.css", "utf8"), { base: resolve("src/styles") });
  for (const css of tailwind.candidatesToCss(["inline-block", "inline-flex", "inline-grid", "inline-table"]))
    assert.doesNotMatch(css, /inline-size/);
});
