// The header, what to expect, the install commands and the footer.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { after, before, describe, test } from "node:test";
import { open, setLetters } from "./browser.mjs";

let site;
before(async () => {
  site = await open();
});
after(() => site?.close());

async function visit(options, run) {
  const context = await site.browser.newContext(options);
  const page = await context.newPage();
  page.setDefaultTimeout(5000);
  await page.goto(site.url, { waitUntil: "networkidle" });
  try {
    await run(page);
  } finally {
    await context.close();
  }
}

const readme = readFileSync("../README.md", "utf8");
/** The first block of commands under a title of the README. */
const commands = (title) => readme.split(`${title}\n`)[1].split("```sh\n")[1].split("```")[0].trim();
const underline = (link) => link.evaluate((e) => getComputedStyle(e, "::after").scale);
const hydrated = (page) => page.waitForFunction(() => !document.querySelector("#install astro-island[ssr]"));
const touch = { hasTouch: true, isMobile: true };

describe("page", { concurrency: 4 }, () => {
  test("every link inside the page has where to go", async () => {
    await visit({}, async (page) => {
      const lost = await page
        .locator('a[href^="#"]')
        .evaluateAll((all) => all.map((a) => a.getAttribute("href")).filter((href) => !document.querySelector(href)));
      assert.deepEqual(lost, []);
    });
  });

  for (const width of [320, 360, 390, 768, 1440]) {
    test(`the menu and the footer fit and can be touched at ${width}`, async () => {
      await visit({ viewport: { width, height: 800 }, ...(width < 900 && touch) }, async (page) => {
        const targets = await page.locator("header a, header button, footer a").evaluateAll((all) =>
          all.map((e) => {
            const { left, right, top, width, height } = e.getBoundingClientRect();
            return { name: e.textContent.trim() || e.ariaLabel, left, right, top, width, height };
          }),
        );
        assert.equal(targets.length, 8);
        for (const { name, left, right, width: w, height } of targets) {
          assert.ok(w >= 44 && height >= 44, `${name} is ${w} × ${height}`);
          assert.ok(left >= 0 && right <= width, `${name} goes from ${left} to ${right}`);
        }
        // From 360 up, the header is one row.
        if (width >= 360) assert.equal(new Set(targets.slice(0, 5).map((t) => t.top)).size, 1);
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
      });
    });
  }

  // The letters a person sets in the browser. The window stays as wide.
  for (const width of [320, 390])
    for (const letters of [20, 24, 32]) {
      test(`large text, ${width} with letters of ${letters}: nothing moves sideways, the menu is on the screen and no text is cut`, () =>
        visit({ viewport: { width, height: 844 }, reducedMotion: "reduce" }, async (page) => {
          await setLetters(page, letters);
          await page.reload({ waitUntil: "networkidle" });
          assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).fontSize), `${letters}px`);
          // The keyboard goes through the menu in the order it is seen.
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

          const moved = await page.evaluate(() => {
            scrollTo({ left: 9999, behavior: "instant" });
            return scrollX;
          });
          assert.equal(moved, 0);
        }));
    }

  test("the menu works with only the keyboard, and shows where the focus is", async () => {
    await visit({}, async (page) => {
      for (const name of ["Skip to content", "Twoup", "What works"]) {
        await page.keyboard.press("Tab");
        const focused = page.locator(":focus");
        assert.equal(await focused.innerText(), name);
        assert.equal(await focused.evaluate((e) => getComputedStyle(e).outlineStyle), "solid");
      }
      await page.keyboard.press("Enter");
      await page.waitForFunction(() => location.hash === "#expect" && scrollY > 0);
    });
  });

  test("a link is underlined under a mouse, and not after a tap", async () => {
    await visit({}, async (page) => {
      const link = page.getByRole("link", { name: "Install", exact: true });
      assert.equal(await underline(link), "0 1");
      await link.hover();
      await page.waitForFunction((e) => getComputedStyle(e, "::after").scale === "1", await link.elementHandle());
    });
    await visit({ viewport: { width: 390, height: 800 }, ...touch }, async (page) => {
      const link = page.getByRole("link", { name: "Install", exact: true });
      await link.tap();
      await page.waitForTimeout(300);
      assert.equal(await underline(link), "0 1");
    });
  });

  test("a button gives under the press", async () => {
    await visit({}, async (page) => {
      const button = page.locator("#install [data-slot=copy-button]").first();
      await button.hover();
      await page.mouse.down();
      await page.waitForFunction((e) => getComputedStyle(e).scale === "0.97", await button.elementHandle());
      await page.mouse.up();
    });
  });

  test("with reduced motion a link fades its underline in, and a button keeps its size", async () => {
    await visit({ reducedMotion: "reduce" }, async (page) => {
      const link = page.getByRole("link", { name: "Install", exact: true });
      assert.equal(await underline(link), "none");
      assert.equal(await link.evaluate((e) => getComputedStyle(e, "::after").transitionProperty), "opacity");
      const button = page.locator("#install [data-slot=copy-button]").first();
      await button.hover();
      await page.mouse.down();
      assert.equal(await button.evaluate((e) => getComputedStyle(e).scale), "none");
      await page.mouse.up();
    });
  });

  test("what to expect is one list of six facts", async () => {
    await visit({}, async (page) => {
      assert.deepEqual(await page.locator("#expect dl dt").allInnerTexts(), [
        "Works today",
        "Samples only",
        "Not yet",
        "On your machine",
        "With GitHub",
        "Built with",
      ]);
      assert.equal(await page.locator("#expect dl").count(), 1);
    });
  });

  for (const width of [390, 1440]) {
    test(`each Copy gives the command of the README at ${width}`, async () => {
      const options = { viewport: { width, height: 800 }, permissions: ["clipboard-read", "clipboard-write"] };
      await visit({ ...options, ...(width < 900 && touch) }, async (page) => {
        const buttons = page.locator("#install [data-slot=copy-button]");
        assert.equal(await buttons.count(), 2);
        const expected = [commands("### Build from source"), "twoup setup"];
        assert.ok(readme.includes(expected[1]));
        for (const [i, text] of expected.entries()) {
          await buttons.nth(i).scrollIntoViewIfNeeded();
          await hydrated(page);
          if (width < 900) await buttons.nth(i).tap();
          else await buttons.nth(i).click();
          await page.waitForFunction((t) => navigator.clipboard.readText().then((c) => c === t), text);
          // Its own height: a button that was just tapped is still a little smaller on screen.
          if (width < 900) assert.equal(await buttons.nth(i).evaluate((e) => e.offsetHeight), 44);
        }
      });
    });
  }

  test("Copy changes at once for a key, and with a fade for a mouse", async () => {
    await visit({ permissions: ["clipboard-read", "clipboard-write"] }, async (page) => {
      const button = page.locator("#install [data-slot=copy-button]").first();
      await button.scrollIntoViewIfNeeded();
      await hydrated(page);
      const transition = () => button.locator("span").first().evaluate((e) => getComputedStyle(e).transitionProperty);
      await button.click();
      assert.notEqual(await transition(), "none");
      await page.keyboard.press("Shift+Tab");
      await page.keyboard.press("Tab");
      assert.equal(await transition(), "none");
    });
  });

  test("without scripts the commands are whole, and there is no Copy", async () => {
    await visit({ javaScriptEnabled: false, viewport: { width: 390, height: 800 } }, async (page) => {
      const shown = await page.locator("#install pre").allInnerTexts();
      assert.deepEqual(shown.map((t) => t.trim()), [commands("### Build from source"), "twoup setup"]);
      // With no Copy above it, the command keeps its own room.
      const room = await page.locator("#install pre").evaluateAll((all) => all.map((e) => getComputedStyle(e).paddingTop));
      assert.deepEqual(room, ["16px", "16px"]);
      assert.equal(await page.locator("#install [data-slot=copy-button]:visible").count(), 0);
    });
  });
});
