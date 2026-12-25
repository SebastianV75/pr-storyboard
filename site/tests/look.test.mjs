import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import { open } from "./browser.mjs";

// Look, on the published page: docs/LANDING.md, "2. Look" and its rows under "By section".
describe("look", { concurrency: 4 }, () => {
  let site;
  before(async () => {
    site = await open();
  });
  after(() => site?.close());

  async function visit(options, run) {
    const context = await site.browser.newContext({ viewport: { width: 1440, height: 900 }, ...options });
    const page = await context.newPage();
    page.setDefaultTimeout(8000);
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    try {
      await page.goto(site.url, { waitUntil: "networkidle" });
      await run(page);
      assert.deepEqual(errors, []);
    } finally {
      await context.close();
    }
  }

  const phone = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
  const at = (page) =>
    page.locator("#look [data-line-clip]").evaluate((e) => parseFloat(getComputedStyle(e).clipPath.split(" ").at(-1)));
  const frames = (page) => page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));
  /** Waits until the hero's opening sweep has finished, so scrolling starts from rest instead of carrying an offset. */
  const opened = async (page, timeout = 6000) => {
    await frames(page);
    await page.waitForFunction(
      () => !document.getAnimations().some((a) => a.animationName === "open" && a.playState !== "finished"),
      { timeout },
    );
    await frames(page);
  };
  /** Waits until the section's line, switch and sample transitions have finished. */
  const settled = async (page, timeout = 5000) => {
    await frames(page);
    await page.waitForFunction(
      () =>
        !document
          .querySelector("#look")
          ?.getAnimations({ subtree: true })
          .some((a) => !a.effect?.target?.closest("h2") && a.playState !== "finished"),
      { timeout },
    );
    await frames(page);
  };
  /** Puts the top of the section at the top of the window, where the line rests, and lets it settle. */
  const show = async (page) => {
    await opened(page);
    await page.evaluate(() => scrollTo(0, document.querySelector("#look").offsetTop + 8));
    await page.locator("#look astro-island:not([ssr])").waitFor({ state: "attached" });
    await settled(page);
  };
  /** Puts the top of an element this far down the window, in window heights. */
  const bring = async (page, selector, to) => {
    await page.evaluate(([selector, to]) => scrollTo(0, document.querySelector(selector).getBoundingClientRect().top + scrollY - innerHeight * to), [selector, to]);
    await settled(page);
  };
  const near = (value, expected, room = 0.6) =>
    assert.ok(Math.abs(value - expected) <= room, `${value} should be about ${expected}`);
  const button = (page, name) => page.getByRole("group", { name: "Sample" }).getByRole("button", { name });
  /** The sample that can be seen on the right of the line. */
  const seen = (page) =>
    page.locator("#look [data-line-clip] [data-sample]").evaluateAll((all) =>
      all.filter((e) => getComputedStyle(e).visibility === "visible" && getComputedStyle(e).opacity === "1").map((e) => e.dataset.sample),
    );
  /** The outlines of the sample in view, by whether they show. */
  const outlines = (page) =>
    page.locator("#look [data-line-clip] [data-sample]:visible svg:visible [data-mark]").evaluateAll((all) =>
      all.map((e) => getComputedStyle(e).opacity === "1"),
    );
  const sentences = {
    "Charts upgrade": "The colors changed. You asked for the same look.",
    "Date picker": "Now it fits the screen.",
    "CSV export": "A PDF export nobody asked for, and 1,284 rows.",
  };
  const said = (page) =>
    page.locator("#look p[aria-hidden] span").evaluateAll((all) => all.filter((e) => getComputedStyle(e).opacity === "1").map((e) => e.textContent));

  for (const [width, height] of [
    [1440, 900],
    [768, 1024],
    [390, 844],
  ])
    test(`${width}: charts come first, and the stage and its buttons fit the window`, () =>
      visit({ viewport: { width, height } }, async (page) => {
        await show(page);
        assert.deepEqual(await seen(page), ["charts"]);
        assert.deepEqual(await said(page), [sentences["Charts upgrade"]]);
        assert.equal(await button(page, "Charts upgrade").getAttribute("aria-pressed"), "true");
        const stage = await page.locator("#look [data-stage]").boundingBox();
        assert.deepEqual([stage.x, stage.width], [0, width]);
        const last = await page.getByRole("group", { name: "Sample" }).boundingBox();
        assert.ok(last.y + last.height <= height, `the buttons end at ${last.y + last.height}`);
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
      }));

  for (const [width, height] of [
    [1440, 900],
    [1366, 768],
    [1280, 800],
    [901, 900],
    [768, 1024],
    [430, 932],
    [412, 915],
    [390, 844],
    [320, 640],
  ])
    test(`${width} x ${height}: each sample shows its change at the line's rest, untouched`, () =>
      visit({ viewport: { width, height } }, async (page) => {
        await opened(page);
        await bring(page, "#look [data-stage]", 0.15);
        await page.locator("#look astro-island:not([ssr])").waitFor({ state: "attached" });
        await settled(page);
        const line = (await at(page)) * (width / 100);
        near(line, width * 0.62, 6);
        for (const name of Object.keys(sentences)) {
          await button(page, name).click();
          await settled(page);
          const shown = await outlines(page);
          assert.ok(shown.length && shown.every(Boolean), `${name}: ${shown}`);
          if (width > 900) {
            const sentence = await page.locator("#look p[aria-hidden] span").first().boundingBox();
            assert.ok(sentence.x > line, `the line at ${line} crosses the sentence at ${sentence.x}`);
          }
        }
        await button(page, "Date picker").click();
        await settled(page);
        // The first rectangle of each drawing is the phone.
        const phone = (side) => page.locator(`#look [data-stage] > :nth-child(${side}) [data-sample="picker"] svg:visible > rect`).first().boundingBox();
        const [was, is] = [await phone(1), await phone(2)];
        assert.ok(was.x >= 0 && was.x + was.width < line, `before: ${JSON.stringify(was)}, line ${line}`);
        assert.ok(is.x > line && is.x + is.width <= width, `after: ${JSON.stringify(is)}, line ${line}`);
      }));

  test("changing the sample changes capture, sentence and mark, and keeps the line", () =>
    visit({}, async (page) => {
      await show(page);
      const box = await page.locator("#look [data-stage]").boundingBox();
      await page.mouse.click(box.width * 0.45, box.y + 200);
      await frames(page);
      near(await at(page), 45);
      for (const [i, name] of ["Charts upgrade", "Date picker", "CSV export"].entries()) {
        await button(page, name).click();
        await settled(page);
        assert.deepEqual(await seen(page), [["charts", "picker", "invoices"][i]]);
        assert.deepEqual(await said(page), [sentences[name]]);
        assert.equal(await page.getByRole("group", { name: "Sample" }).getByRole("button", { pressed: true }).innerText(), name);
        const [mark, on] = await Promise.all([page.locator("#look [data-switch-mark]").boundingBox(), button(page, name).boundingBox()]);
        near(mark.x, on.x, 2);
        near(mark.width, on.width, 2);
        near(await at(page), 45);
      }
      assert.equal(await page.locator("#look").getByRole("img", { name: /Export PDF button that nobody asked for/ }).count(), 1);
      assert.equal(await page.getByRole("img", { name: /orange and purple/ }).count(), 0, "only the sample in view is read");
    }));

  test("a click during a change goes on to the last sample chosen", () =>
    visit({}, async (page) => {
      await show(page);
      // Slow enough that a busy machine still finds the fade under way.
      await page.addStyleTag({ content: ":root { --time-state: 3s }" });
      await button(page, "Date picker").click();
      await page.waitForFunction(
        () => {
          const o = Number(getComputedStyle(document.querySelector('#look [data-line-clip] [data-sample="picker"]')).opacity);
          return o > 0 && o < 1;
        },
        { timeout: 3000 },
      );
      const halfway = await page.locator('#look [data-line-clip] [data-sample="picker"]').evaluate((e) => Number(getComputedStyle(e).opacity));
      assert.ok(halfway > 0 && halfway < 1, `it fades: ${halfway}`);
      await button(page, "CSV export").click();
      await settled(page, 8000);
      assert.deepEqual(await seen(page), ["invoices"]);
      assert.deepEqual(await said(page), [sentences["CSV export"]]);
    }));

  test("a key changes the sample at once", () =>
    visit({}, async (page) => {
      await show(page);
      await button(page, "Date picker").press("Enter");
      await frames(page);
      assert.deepEqual(await seen(page), ["picker"]);
      assert.deepEqual(await said(page), [sentences["Date picker"]]);
      await button(page, "CSV export").press(" ");
      await frames(page);
      assert.deepEqual(await seen(page), ["invoices"]);
    }));

  test("an outline shows when the line uncovers it, and hides when it is covered again", () =>
    visit({}, async (page) => {
      await show(page);
      await button(page, "CSV export").click();
      await settled(page);
      // At its rest both changes are outlined.
      near(await at(page), 62);
      assert.deepEqual(await outlines(page), [true, true]);
      const slider = page.locator("#look [data-stage]");
      const box = await slider.boundingBox();
      await page.mouse.click(box.width * 0.95, box.y + 100);
      await settled(page);
      assert.deepEqual(await outlines(page), [false, false]);
      await page.mouse.click(box.width * 0.3, box.y + 100);
      await settled(page);
      assert.deepEqual(await outlines(page), [true, true]);
    }));

  test("narrow: the outlines appear as the line comes in, and hide again on the way back", () =>
    visit(phone, async (page) => {
      // The stage just in view: its line is still on the right.
      await bring(page, "#look [data-stage]", 0.85);
      near(await at(page), 88, 1);
      assert.deepEqual(await outlines(page), [false]);
      await show(page);
      near(await at(page), 62);
      await button(page, "CSV export").click();
      await settled(page);
      assert.deepEqual(await outlines(page), [true, true]);
      await bring(page, "#look [data-stage]", 0.85);
      assert.deepEqual(await outlines(page), [false, false]);
    }));

  test("the line travels from the hero's rest to 62%, and back with the scroll", () =>
    visit({}, async (page) => {
      await opened(page);
      // The stage is below the window for part of the way, so it is the shared line that is asked.
      const line = () => page.locator("[data-line-root] [data-line-move]").evaluate((e) => parseFloat(getComputedStyle(e).translate));
      near(await line(), 50);
      await show(page);
      near(await line(), 62);
      // Halfway from 92% to 42% of the window.
      await bring(page, "#look", 0.67);
      near(await line(), 56, 1);
      await bring(page, "#look", 0.8);
      near(await line(), 51.8, 1);
      await bring(page, "#look", 0.95);
      near(await line(), 50);
    }));

  test("the two halves of the heading come out once, and stay when the page goes back", () =>
    visit({}, async (page) => {
      const heading = page.locator("#look h2");
      assert.equal(await heading.getAttribute("data-motion"), "waiting");
      await show(page);
      await page.waitForFunction(() => document.querySelector("#look h2")?.getAttribute("data-motion") === "playing", { timeout: 5000 });
      assert.equal(await heading.getAttribute("data-motion"), "playing");
      await page.evaluate(() => scrollTo(0, 0));
      await page.waitForFunction(() => document.querySelector("#look h2")?.getAttribute("data-motion") === null, { timeout: 5000 });
      await show(page);
      assert.equal(await heading.getAttribute("data-motion"), null);
      assert.equal(await heading.locator("span").first().evaluate((e) => getComputedStyle(e).clipPath), "none");
    }));

  test("with reduced motion, nothing slides and the line stands at its rest", () =>
    visit({ reducedMotion: "reduce" }, async (page) => {
      assert.equal(await page.locator("#look h2").getAttribute("data-motion"), null);
      await show(page);
      near(await at(page), 62);
      await button(page, "Date picker").click();
      assert.equal(await page.locator("#look [data-switch-mark]").evaluate((e) => getComputedStyle(e).transitionProperty), "none");
      await settled(page);
      assert.deepEqual(await seen(page), ["picker"]);
    }));

  test("without scripts, the first sample is whole and no button is offered", () =>
    visit({ javaScriptEnabled: false }, async (page) => {
      near(await at(page), 62);
      assert.deepEqual(await seen(page), ["charts"]);
      assert.equal(await page.getByRole("group", { name: "Sample" }).count(), 0);
      assert.ok(await page.locator("#look p[aria-hidden]").getByText(sentences["Charts upgrade"]).isVisible());
      assert.deepEqual(await outlines(page), [true]);
    }));
});
