import assert from "node:assert/strict";
import { globSync, readFileSync } from "node:fs";
import { test } from "node:test";

// Colors, sizes and radii have one home, styles/tokens.css. Tailwind ignores a class it doesn't
// know without a word, so this also catches the ones that no longer exist.
const loose = [
  [/#[0-9a-f]{3,8}\b(?=["'\])])/gi, "a color"],
  [/\b(?:rgba?|hsla?|oklch)\(/g, "a color"],
  [/\b(?:bg|text|border|ring|fill|stroke|decoration|outline)-(?:white|black|(?:gray|neutral|zinc|slate|stone|red|green|blue|amber|yellow)-\d+)\b/g, "a color of Tailwind's palette"],
  [/\b(?:text|leading|tracking|font|rounded|shadow|max-w|w|h|p[xytrbl]?|m[xytrbl]?|gap(?:-[xy])?|ring|duration|ease|z)-\[-?[\d.][^\]]*\]/g, "a measure"],
  [/(?<![\w-])(?:text-(?:xs|sm|base|lg|\dxl|xl)|leading-|tracking-)/g, "a type size: use type-*"],
];

test("components take their values from the tokens", () => {
  const found = [];
  for (const file of globSync("src/{components,pages}/**/*.{astro,tsx}")) {
    readFileSync(file, "utf8")
      .split("\n")
      .forEach((line, i) => {
        for (const [pattern, what] of loose)
          for (const [text] of line.matchAll(pattern)) found.push(`${file}:${i + 1}: ${text} is ${what}`);
      });
  }
  assert.deepEqual(found, []);
});
