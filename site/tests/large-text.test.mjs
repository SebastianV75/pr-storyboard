// The page for who reads with large letters on a phone.
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import { open, setLetters } from "./browser.mjs";

let site;
before(async () => {
  site = await open();
});
after(() => site?.close());

async function visit(width, letters, run) {
  const context = await site.browser.newContext({ viewport: { width, height: 844 }, reducedMotion: "reduce" });
  const page = await context.newPage();
  page.setDefaultTimeout(5000);
  try {
    await setLetters(page, letters);
    await page.goto(site.url, { waitUntil: "networkidle" });
    assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).fontSize), `${letters}px`);
    await run(page);
  } finally {
    await context.close();
  }
}

describe("large text", { concurrency: 4 }, () => {
  for (const width of [320, 390])
    for (const letters of [20, 24, 32]) {
      test(`${width} with letters of ${letters}: the page doesn't move sideways`, () =>
        visit(width, letters, async (page) => {
          const moved = await page.evaluate(() => {
            scrollTo({ left: 9999, behavior: "instant" });
            return scrollX;
          });
          assert.equal(moved, 0);
        }));

      test(`${width} with letters of ${letters}: the menu and the theme switch are on the screen, in the order of the keyboard`, () =>
        visit(width, letters, async (page) => {
          await page.keyboard.press("Tab"); // Skip to content
          let last;
          for (const name of ["Twoup", "What works", "Install", "GitHub", "Switch between light and dark"]) {
            await page.keyboard.press("Tab");
            const at = await page.locator(":focus").evaluate((e) => {
              const { left, right, top, bottom } = e.getBoundingClientRect();
              return { name: e.ariaLabel || e.textContent.trim(), left, right, top, bottom, outline: getComputedStyle(e).outlineStyle };
            });
            assert.equal(at.name, name);
            assert.equal(at.outline, "solid");
            assert.ok(at.left >= 0 && at.right <= width, `${name} goes from ${at.left} to ${at.right}`);
            // Further along the row, or in a row below.
            if (last) assert.ok(at.top >= last.bottom - 1 || (at.top === last.top && at.left >= last.right - 1), `${name} is not after ${last.name}`);
            last = at;
          }
        }));

      test(`${width} with letters of ${letters}: no text to read is cut or covered`, () =>
        visit(width, letters, async (page) => {
          const cut = await page.evaluate(() => {
            /** Where the letters are, and not their box. */
            const ink = (e) => {
              // The columns of a number that rolls are taller than what shows.
              const digits = e.querySelector("[data-piece=number] > [aria-hidden]");
              if (digits) return digits.getBoundingClientRect();
              const range = document.createRange();
              range.selectNodeContents(e);
              return range.getBoundingClientRect();
            };
            const found = [];
            for (const e of document.querySelectorAll("main :is(h1, h2) > span, main h2, main a, #look button, #answer button, #answer [data-stage] .type-title > span, #numbers [data-stage] p > span:not(.sr-only)")) {
              if (!e.offsetWidth) continue;
              const { left, right } = ink(e);
              const box = e.closest("button")?.getBoundingClientRect() ?? { left: 0, right: innerWidth };
              if (left < box.left - 0.5 || right > box.right + 0.5) found.push(`${e.textContent.trim()}: ${left} to ${right}`);
            }
            const stage = document.querySelector("#numbers [data-stage]");
            const handle = stage.querySelector("[data-line-move] > div > span").getBoundingClientRect();
            for (const e of stage.querySelectorAll("p > span:not(.sr-only)")) {
              const text = ink(e);
              if (text.bottom > stage.getBoundingClientRect().bottom + 0.5) found.push(`${e.textContent} is under the stage`);
              if (text.left < handle.right && text.right > handle.left && text.top < handle.bottom && text.bottom > handle.top) found.push(`the handle covers ${e.className}`);
            }
            for (const row of document.querySelectorAll("#queue [data-was] p:first-child")) {
              const [title, age] = [...row.children].map(ink);
              if (title.right > age.left) found.push(`${row.textContent.trim()} overlap`);
            }
            return found;
          });
          assert.deepEqual(cut, []);
        }));
    }
});
