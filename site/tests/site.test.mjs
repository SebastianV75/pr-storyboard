import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import AxeBuilder from "@axe-core/playwright";
import { open } from "./browser.mjs";

let site;
before(async () => {
  site = await open();
});
after(() => site?.close());

async function visit(options, run) {
  const context = await site.browser.newContext({ reducedMotion: "reduce", ...options });
  const page = await context.newPage();
  page.setDefaultTimeout(5000);
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  await page.goto(site.url, { waitUntil: "networkidle" });
  await run(page);
  assert.deepEqual(errors, []);
  await context.close();
}

describe("site", { concurrency: 4 }, () => {
  test("without scripts it keeps the system's theme and offers nothing that can't work", async () => {
    for (const [colorScheme, background] of [
      ["dark", "rgb(10, 10, 10)"],
      ["light", "rgb(242, 242, 239)"],
    ]) {
      await visit({ javaScriptEnabled: false, colorScheme }, async (page) => {
        assert.equal(await page.locator("html").evaluate((e) => getComputedStyle(e).backgroundColor), background);
        assert.equal(await page.locator("#hero button:visible").count(), 0);
        assert.equal(await page.locator("[data-slot=copy-button]:visible, [data-theme]:visible").count(), 0);
        assert.equal(await page.getByText("Drag the line").isVisible(), false);
        const shots = await page
          .locator("picture:visible img")
          .evaluateAll((all) => all.map((e) => e.getAttribute("src")));
        assert.equal(shots.length, 1);
        assert.match(shots[0], new RegExp(`window-${colorScheme}-`));
      });
    }
  });

  test("a command is copied, said out loud, and the button keeps its size and the focus", async () => {
    for (const api of [true, false]) {
      await visit({ permissions: ["clipboard-read", "clipboard-write"] }, async (page) => {
        // Over plain HTTP there is no clipboard API to write with.
        if (!api) await page.evaluate(() => Object.defineProperty(navigator.clipboard, "writeText", { value: undefined }));
        const button = page.getByRole("button", { name: "Commands to build Twoup from source" });
        await button.scrollIntoViewIfNeeded();
        await page.locator("#install astro-island:not([ssr])").first().waitFor({ state: "attached" });
        const { width } = await button.boundingBox();
        await button.focus();
        await page.evaluate(() => getSelection().selectAllChildren(document.querySelector("h1")));
        const selected = await page.evaluate(() => getSelection().toString());
        await page.keyboard.press("Enter");
        const said = page.locator("#install [role=status]").first();
        await page.waitForFunction((e) => e.textContent === "Copied", await said.elementHandle());
        assert.match(await page.evaluate(() => navigator.clipboard.readText()), /^git clone .*\ncd twoup\n/);
        assert.match(await button.getAttribute("aria-label"), /^Copied: /);
        assert.equal((await button.boundingBox()).width, width);
        assert.equal(await button.evaluate((e) => e === document.activeElement), true);
        assert.equal(await page.evaluate(() => getSelection().toString()), selected);
        // Copying again before the word goes away is new text, so it is announced again.
        await said.evaluate((e) => (e.firstChild.dataset.first = ""));
        await page.keyboard.press("Enter");
        await page.waitForFunction(
          (e) => e.textContent === "Copied" && !e.querySelector("[data-first]"),
          await said.elementHandle(),
        );
        await page.waitForFunction((e) => e.textContent === "", await said.elementHandle());
        assert.equal(await button.getAttribute("data-status"), "idle");
      });
    }
  });

  test("a copy that fails says so", async () => {
    await visit({}, async (page) => {
      await page.evaluate(() => {
        Object.defineProperty(navigator.clipboard, "writeText", { value: undefined });
        document.execCommand = () => false;
      });
      const button = page.getByRole("button", { name: "Commands to build Twoup from source" });
      await button.scrollIntoViewIfNeeded();
      await button.click();
      await page.locator("#install [role=status]", { hasText: "Could not copy" }).first().waitFor({ state: "attached" });
      assert.match(await button.getAttribute("aria-label"), /^Failed: /);
      assert.equal(await page.locator("textarea[readonly]").count(), 0);
    });
  });

  test("a copy button shows only once it works, in the space it already had", async () => {
    const context = await site.browser.newContext();
    const page = await context.newPage();
    await page.route("**/_astro/*.js", (route) => route.abort());
    await page.goto(site.url, { waitUntil: "networkidle" });
    const button = page.locator("#install [data-slot=copy-button]").first();
    assert.equal(await button.isVisible(), false);
    assert.equal(await button.evaluate((e) => e.offsetWidth), 64);
    await context.close();
  });

  test("the headline fits a 320 px screen", async () => {
    await visit({ viewport: { width: 320, height: 700 } }, async (page) => {
      // Where the letters end, not the boxes, which take the whole width.
      const right = await page.locator("h1").evaluate((h) => {
        const range = document.createRange();
        const texts = document.createTreeWalker(h, NodeFilter.SHOW_TEXT);
        let right = 0;
        for (let text; (text = texts.nextNode()); ) {
          range.selectNodeContents(text);
          for (const r of range.getClientRects()) right = Math.max(right, r.right);
        }
        return right;
      });
      assert.ok(right <= 304, `the text ends at ${right}`);
    });
  });

  for (const width of [360, 768, 1440]) {
    for (const colorScheme of ["light", "dark"]) {
      test(`no accessibility problems at ${width}, ${colorScheme}`, async () => {
        await visit({ viewport: { width, height: 900 }, colorScheme }, async (page) => {
          const check = async (when) => {
            const { violations } = await new AxeBuilder({ page })
              .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"])
              .analyze();
            assert.deepEqual(
              violations.map(
                (v) => `${when}: ${v.id}: ${v.nodes.map((n) => n.html.slice(0, 160)).join(" | ")}`,
              ),
              [],
            );
          };
          assert.equal(
            await page.evaluate(() => document.documentElement.scrollWidth),
            width,
            "no sideways scroll",
          );
          await check("start");
        });
      });
    }
  }
});
