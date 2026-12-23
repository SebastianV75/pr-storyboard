import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import AxeBuilder from "@axe-core/playwright";
import { open } from "./browser.mjs";

// The shared pieces of the landing page, on /components/line. The published page doesn't use them yet.
describe("the line", { concurrency: 4 }, () => {
  let site;
  before(async () => {
    site = await open({}, "dev");
    // The first visit compiles the page.
    await site.page.goto(new URL("components/line", site.url).href, { waitUntil: "networkidle" });
  });
  after(() => site?.close());

  async function visit(options, run) {
    const context = await site.browser.newContext({ viewport: { width: 1440, height: 900 }, ...options });
    const page = await context.newPage();
    page.setDefaultTimeout(8000);
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    try {
      await page.goto(new URL("components/line", site.url).href, { waitUntil: "networkidle" });
      await run(page);
      assert.deepEqual(errors, []);
    } finally {
      await context.close();
    }
  }

  /** Where the line of a section is, in percent. */
  const at = (page, id) =>
    page.locator(`${id} [data-line-clip]`).evaluate((e) => parseFloat(getComputedStyle(e).clipPath.split(" ").at(-1)));
  const frames = (page) => page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));
  /** Leaves the top of a section at a part of the height of the window. */
  const scrollTo = async (page, id, part = 0.2) => {
    await page.locator(id).evaluate((e, part) => scrollTo(0, scrollY + e.getBoundingClientRect().top - innerHeight * part), part);
    await frames(page);
  };
  const near = (value, expected, room = 0.6) =>
    assert.ok(Math.abs(value - expected) <= room, `${value} should be about ${expected}`);
  const opened = (page) => page.waitForTimeout(1500);
  /** Sets how fast CSS moves, so a busy machine still finds the opening under way. */
  const pace = async (page) => {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Animation.enable");
    return (playbackRate) => cdp.send("Animation.setPlaybackRate", { playbackRate });
  };
  const sliders = (page) =>
    page.locator("[data-line-slider]").evaluateAll((all) => all.filter((e) => e.checkVisibility({ visibilityProperty: true })).length);
  const rests = { "#hero": 50, "#look": 62, "#answer": 44, "#queue": 38, "#numbers": 73 };

  test("opens once, from the right to its first rest, and the line goes with it", () =>
    visit({}, async (page) => {
      const rate = await pace(page);
      await rate(0.1);
      await page.reload({ waitUntil: "commit" });
      await page.locator("#expect").waitFor();
      const [stage, line] = await page.evaluate(() =>
        ["#hero [data-line-move]", "[data-line-root] [data-line-move]"].map((s) => parseFloat(getComputedStyle(document.querySelector(s)).translate)),
      );
      assert.ok(stage > 60, `it comes from the right: ${stage}`);
      near(line, stage, 0.01);
      await rate(1);
      await opened(page);
      near(await at(page, "#hero"), 50);
    }));

  test("a scroll takes the opening from where it is", () =>
    visit({}, async (page) => {
      await (await pace(page))(0.1);
      await page.reload({ waitUntil: "load" });
      const before = await at(page, "#hero");
      await page.mouse.wheel(0, 40);
      await page.waitForTimeout(100);
      const after = await at(page, "#hero");
      assert.ok(after > 51 && after <= before, `${before}, then ${after}`);
      await page.waitForTimeout(1500);
      near(await at(page, "#hero"), after, 0.1);
    }));

  test("follows the scroll from rest to rest, down and up", () =>
    visit({}, async (page) => {
      await opened(page);
      for (const [id, rest] of [...Object.entries(rests), ...Object.entries(rests).reverse()]) {
        await scrollTo(page, id);
        near(await at(page, id), rest);
      }
      await scrollTo(page, "#look", 0.67);
      const middle = await at(page, "#look");
      near(middle, 56, 1);
      await page.waitForTimeout(200);
      near(await at(page, "#look"), middle, 0.01);
    }));

  test("leaves before the sections without a rest", () =>
    visit({}, async (page) => {
      // Halfway from 92% to 60% of the window.
      await scrollTo(page, "#expect", 0.76);
      near(await page.locator("[data-line-root]").evaluate((e) => Number(getComputedStyle(e).opacity)), 0.5, 0.05);
      await scrollTo(page, "#expect", 0.1);
      assert.ok(await page.locator("[data-line-root]").evaluate((e) => getComputedStyle(e).visibility === "hidden"));
      assert.equal(await sliders(page), 0);
      await scrollTo(page, "#numbers");
      assert.equal(await sliders(page), 1);
    }));

  test("moves with the mouse, on the stage and on the handle, and goes back with the scroll", () =>
    visit({}, async (page) => {
      await opened(page);
      const box = await page.locator("#hero [data-stage]").boundingBox();
      await page.mouse.move(1000, box.y + 40);
      await page.mouse.down();
      await page.mouse.move(360, box.y + 60, { steps: 5 });
      await page.mouse.up();
      await frames(page);
      near(await at(page, "#hero"), 25);
      const handle = await page.locator("[data-line-root] span").first().boundingBox();
      await page.mouse.move(handle.x + 5, handle.y + 20);
      await page.mouse.down();
      await frames(page);
      near(await at(page, "#hero"), 25, 0.1);
      await page.mouse.move(handle.x + 5 + 144, handle.y + 20, { steps: 5 });
      await page.mouse.up();
      await frames(page);
      near(await at(page, "#hero"), 35);
      await scrollTo(page, "#queue");
      near(await at(page, "#queue"), 38);
    }));

  test("a drag stops the opening", () =>
    visit({}, async (page) => {
      await page.reload({ waitUntil: "commit" });
      await page.waitForLoadState("load");
      const box = await page.locator("#hero [data-stage]").boundingBox();
      await page.mouse.click(288, box.y + 40);
      await opened(page);
      near(await at(page, "#hero"), 20);
    }));

  test("moves with the keyboard, and says where it is", () =>
    visit({}, async (page) => {
      await opened(page);
      assert.equal(await sliders(page), 1);
      const slider = page.locator("[data-line-root] [data-line-slider]");
      await page.keyboard.press("Tab");
      assert.ok(await slider.evaluate((e) => e === document.activeElement));
      await page.keyboard.press("ArrowRight");
      await page.keyboard.press("ArrowRight");
      await frames(page);
      near(await at(page, "#hero"), 58);
      assert.equal(await slider.getAttribute("aria-valuetext"), "58% before, 42% after");
      await page.keyboard.press("Home");
      await frames(page);
      near(await at(page, "#hero"), 0);
      assert.equal(await slider.getAttribute("aria-valuetext"), "All after");
    }));

  for (const width of [1440, 390])
    test(`${width}: wipes when a section asks, and swaps while covered`, () =>
      visit({ viewport: { width, height: 900 } }, async (page) => {
        await scrollTo(page, "#answer", 0.05);
        await page.locator("#answer astro-island:not([ssr])").waitFor({ state: "attached" });
        await page.waitForTimeout(900);
        const rest = await at(page, "#answer");
        // Written down in the page, because it lasts less than a trip to the test.
        await page.locator("#answer").evaluate((e) => {
          const button = e.querySelector("button");
          new MutationObserver(() => (window.swapped ??= parseFloat(getComputedStyle(e.querySelector("[data-line-clip]")).clipPath.split(" ").at(-1)))).observe(button, { subtree: true, childList: true, characterData: true });
        });
        await page.getByRole("button", { name: "Request changes" }).click();
        await page.getByRole("button", { name: "Start over" }).waitFor();
        near(await page.evaluate(() => window.swapped), 100, 1);
        await page.waitForTimeout(900);
        near(await at(page, "#answer"), rest);
      }));

  test("a drag during the wipe takes the line, and the change still lands", () =>
    visit({}, async (page) => {
      await scrollTo(page, "#answer", 0.05);
      await page.locator("#answer astro-island:not([ssr])").waitFor({ state: "attached" });
      const box = await page.locator("#answer [data-stage]").boundingBox();
      await page.getByRole("button", { name: "Request changes" }).click();
      await page.mouse.click(288, box.y + 40);
      await page.getByRole("button", { name: "Start over" }).waitFor();
      await page.waitForTimeout(1200);
      near(await at(page, "#answer"), 20);
    }));

  /** Ready to ask for a wipe, with every position of the line written down from then on. */
  const ready = async (page) => {
    await scrollTo(page, "#answer", 0.05);
    await page.locator("#answer astro-island:not([ssr])").waitFor({ state: "attached" });
    await page.waitForTimeout(900);
    await page.evaluate(() => {
      window.path = [];
      const look = () => {
        window.path.push(parseFloat(getComputedStyle(document.querySelector("[data-line-root] [data-line-move]")).translate));
        requestAnimationFrame(look);
      };
      look();
    });
  };

  test("a second wipe goes on from where the first is", () =>
    visit({}, async (page) => {
      await ready(page);
      const swaps = await page.evaluate(async () => {
        const { wipe } = await import("/src/lib/line.ts");
        const at = [];
        const ask = () => wipe(document.querySelector("#answer button"), () => at.push(window.path.at(-1)));
        const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
        const all = [ask()];
        await wait(180);
        all.push(ask());
        await wait(450);
        all.push(ask());
        await Promise.all(all);
        return at;
      });
      assert.equal(swaps.length, 3);
      for (const x of swaps) assert.ok(x > 80, `it changes while covered: ${swaps}`);
      const back = (await page.evaluate(() => window.path)).slice(-1)[0];
      near(back, 44);
      const path = await page.evaluate(() => window.path);
      assert.ok(path.filter((x, i) => i && Math.abs(x - path[i - 1]) > 30).length === 0, `no jumps: ${path.map(Math.round)}`);
    }));

  test("a wipe that is left behind changes at once and doesn't cross the next section", () =>
    visit({}, async (page) => {
      await ready(page);
      // Asked for and left in one go: on a busy machine the line would be across before a second call.
      await page.getByRole("button", { name: "Request changes" }).evaluate((button) => {
        button.click();
        const next = document.querySelector("#queue");
        scrollTo(0, scrollY + next.getBoundingClientRect().top - innerHeight * 0.2);
      });
      await frames(page);
      await page.evaluate(() => (window.path = []));
      await page.getByRole("button", { name: "Start over" }).waitFor({ state: "attached" });
      await page.waitForTimeout(900);
      assert.ok(Math.max(...(await page.evaluate(() => window.path))) < 90);
      near(await at(page, "#queue"), 38);
    }));

  test("a wipe can be cancelled", () =>
    visit({}, async (page) => {
      await ready(page);
      const swapped = await page.evaluate(async () => {
        const { wipe } = await import("/src/lib/line.ts");
        const control = new AbortController();
        let swapped = false;
        const done = wipe(document.querySelector("#answer button"), () => (swapped = true), control.signal);
        setTimeout(() => control.abort(), 100);
        await done;
        return swapped;
      });
      await frames(page);
      assert.equal(swapped, false);
      near(await at(page, "#answer"), 44);
    }));

  test("a stage drawn again under the line is never seen at its rest, and cancelling one of two wipes leaves the other", () =>
    visit({}, async (page) => {
      await ready(page);
      const [clips, swaps] = await page.evaluate(async () => {
        const { wipe } = await import("/src/lib/line.ts");
        const button = document.querySelector("#answer button");
        const control = new AbortController();
        const clips = [];
        const swaps = [];
        const cancelled = wipe(button, () => swaps.push("cancelled"), control.signal);
        const done = wipe(button, () => {
          swaps.push("kept");
          const stage = document.querySelector("#answer [data-stage]");
          const again = stage.cloneNode(true);
          for (const e of again.querySelectorAll("[data-line-clip], [data-line-move]")) e.removeAttribute("style");
          stage.replaceWith(again);
          const look = () => {
            clips.push(parseFloat(getComputedStyle(document.querySelector("#answer [data-line-clip]")).clipPath.split(" ").at(-1)));
            if (clips.length < 4) requestAnimationFrame(look);
          };
          // After the observer and before the paint.
          setTimeout(look);
        });
        setTimeout(() => control.abort(), 100);
        await Promise.all([cancelled, done]);
        return [clips, swaps];
      });
      assert.deepEqual(swaps, ["kept"]);
      assert.ok(clips.length === 4 && Math.min(...clips) > 85, `it stays covered: ${clips}`);
    }));

  for (const width of [1440, 390])
    test(`${width}: a stage that an island draws again still follows the line`, () =>
      visit({ viewport: { width, height: 900 } }, async (page) => {
        await scrollTo(page, "#look", 0.1);
        await page.locator("#look [data-stage]").evaluate((e) => e.replaceWith(e.cloneNode(true)));
        await frames(page);
        const slider = page.locator(`${width > 900 ? "[data-line-root]" : "#look"} [data-line-slider]`);
        const mark = page.locator("#look [data-mark]");
        await slider.press("End");
        await frames(page);
        near(await at(page, "#look"), 100);
        assert.equal(await mark.getAttribute("data-covered"), "");
        await mark.evaluate((e) => {
          const again = e.cloneNode(true);
          again.removeAttribute("data-covered");
          e.replaceWith(again);
        });
        await frames(page);
        assert.equal(await mark.getAttribute("data-covered"), "");
        await slider.press("Home");
        await frames(page);
        assert.equal(await mark.getAttribute("data-covered"), null);
      }));

  test("a pointer let go out of the page lets the line go, and Alt leaves the arrows to the browser", () =>
    visit({}, async (page) => {
      await opened(page);
      const box = await page.locator("#hero [data-stage]").boundingBox();
      await page.mouse.move(300, box.y + 40);
      await page.mouse.down();
      await page.evaluate(() => {
        const move = (clientX, buttons) => document.dispatchEvent(new PointerEvent("pointermove", { pointerId: 1, clientX, buttons, bubbles: true }));
        move(720, 0);
        move(1000, 0);
      });
      await frames(page);
      near(await at(page, "#hero"), (300 / 1440) * 100);
      await page.mouse.up();
      const free = (altKey) =>
        page.locator("[data-line-root] [data-line-slider]").evaluate(
          (e, altKey) => e.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", altKey, bubbles: true, cancelable: true })),
          altKey,
        );
      assert.deepEqual([await free(true), await free(false)], [true, false]);
    }));

  test("narrow: the handle stays under the pointer where it was grabbed", () =>
    visit({ viewport: { width: 768, height: 1024 } }, async (page) => {
      await opened(page);
      const handle = page.locator("#hero [data-line-move] span").last();
      const box = await handle.boundingBox();
      await page.mouse.move(box.x + 6, box.y + 20);
      await page.mouse.down();
      await frames(page);
      near(await at(page, "#hero"), 50, 0.1);
      assert.equal(await page.locator("#hero [data-stage]").getAttribute("data-held"), "");
      await page.mouse.up();
      await frames(page);
      assert.equal(await page.locator("#hero [data-stage]").getAttribute("data-held"), null);
    }));

  test("a piece that played goes to its end when it leaves, at any speed", () =>
    visit({}, async (page) => {
      const list = page.locator("#queue [data-sort]");
      await scrollTo(page, "#queue", 0.3);
      assert.equal(await list.getAttribute("data-motion"), "playing");
      for (let i = 0; i < 14; i++) {
        await page.evaluate(() => scrollBy(0, -80));
        await frames(page);
      }
      assert.equal(await list.getAttribute("data-motion"), null);
      // The attribute alone would leave the rows on their way.
      assert.equal(await list.evaluate((e) => e.getAnimations({ subtree: true }).filter((a) => a.playState === "running").length), 0);
    }));

  for (const [name, options] of [
    ["narrow", { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true }],
    ["tablet", { viewport: { width: 768, height: 1024 }, hasTouch: true, isMobile: true }],
  ])
    test(`${name}: each stage has its own, which follows the scroll and a finger`, () =>
      visit(options, async (page) => {
        assert.equal(await sliders(page), 5);
        await opened(page);
        near(await at(page, "#hero"), 50);
        for (const [id, rest] of Object.entries({ "#look": 62, "#queue": 4, "#numbers": 58, "#answer": 44 })) {
          const stage = `${id} [data-stage]`;
          await scrollTo(page, stage, 0.86);
          near(await at(page, id), 88);
          await scrollTo(page, stage, 0.6);
          near(await at(page, id), (88 + rest) / 2, 1);
          await scrollTo(page, stage, 0.3);
          near(await at(page, id), rest);
        }
        await page.evaluate(() => scrollTo(0, 320));
        await frames(page);
        near(await at(page, "#hero"), 30);
        await page.evaluate(() => scrollTo(0, 0));
        await page.waitForTimeout(200);
        near(await at(page, "#hero"), 50);

        const stage = page.locator("#hero [data-stage]");
        const cdp = await page.context().newCDPSession(page);
        const swipe = async (dx, dy) => {
          const box = await stage.boundingBox();
          const [x, y] = [box.x + box.width / 2, box.y + 200];
          await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
          for (let i = 1; i <= 10; i++) {
            await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: x + (dx * i) / 10, y: y + (dy * i) / 10 }] });
            await page.waitForTimeout(16);
          }
          await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
          await page.waitForTimeout(100);
        };
        await swipe(-120, 0);
        near(await at(page, "#hero"), 50 - (120 / options.viewport.width) * 100, 1);
        await swipe(0, -120);
        assert.ok((await page.evaluate(() => scrollY)) > 40, "the page scrolls");
        assert.equal(await page.locator("#hero [data-line-slider]").getAttribute("aria-valuetext"), await page.locator("#hero [data-line-move]").evaluate((e) => {
          const v = Math.round(parseFloat(getComputedStyle(e).translate));
          return `${v}% before, ${100 - v}% after`;
        }));
      }));

  test("with reduced motion, each stage has its own at its rest, and nothing moves by itself", () =>
    visit({ reducedMotion: "reduce" }, async (page) => {
      assert.equal(await sliders(page), 5);
      for (const [id, rest] of Object.entries(rests)) near(await at(page, id), rest);
      await scrollTo(page, "#answer", 0.05);
      await page.locator("#answer astro-island:not([ssr])").waitFor();
      await page.getByRole("button", { name: "Request changes" }).click();
      await page.getByRole("button", { name: "Start over" }).waitFor();
      near(await at(page, "#answer"), 44);
      assert.equal(await page.locator("[data-arrive][data-motion]").count(), 0);
      await page.locator("#queue [data-line-slider]").press("ArrowRight");
      await frames(page);
      near(await at(page, "#queue"), 42);
    }));

  test("changes between one line and many with the width", () =>
    visit({}, async (page) => {
      await opened(page);
      await page.setViewportSize({ width: 800, height: 900 });
      await frames(page);
      assert.equal(await sliders(page), 5);
      await page.setViewportSize({ width: 1200, height: 900 });
      await frames(page);
      assert.equal(await sliders(page), 1);
      await scrollTo(page, "#queue");
      near(await at(page, "#queue"), 38);
    }));

  test("without scripts, everything stands at its rest and is complete", () =>
    visit({ javaScriptEnabled: false }, async (page) => {
      assert.equal(await sliders(page), 0);
      for (const [id, rest] of Object.entries(rests)) near(await at(page, id), rest);
      assert.equal(await page.locator("[data-arrive][data-motion]").count(), 0);
      const digits = page.locator("#numbers [data-digit]");
      assert.equal((await digits.evaluateAll((all) => all.map((e) => getComputedStyle(e).getPropertyValue("--at")))).join(""), "310");
    }));

  /** The digits that show, by where their columns are. */
  const digits = (number) =>
    number.locator("[data-digit]").evaluateAll((cells) =>
      cells.map((cell) => {
        const column = cell.lastElementChild;
        if (!column || getComputedStyle(cell).opacity === "0") return "";
        return Math.round(-new DOMMatrix(getComputedStyle(column).transform).m42 / (column.offsetHeight / 11));
      }).join(""),
    );

  test("a number waits below the window, rolls once, and always reads as its value", () =>
    visit({}, async (page) => {
      const number = page.locator("#numbers [data-piece=number]");
      assert.equal(await digits(number), "840");
      assert.equal(await number.locator(".sr-only").textContent(), "310");
      const { width } = await number.boundingBox();
      await scrollTo(page, "#numbers");
      await page.waitForTimeout(1100);
      assert.equal(await digits(number), "310");
      assert.equal((await number.boundingBox()).width, width);
      await page.evaluate(() => scrollTo(0, 0));
      await page.locator("#numbers [data-piece=number]:not([data-motion])").waitFor({ state: "attached" });
      await scrollTo(page, "#numbers");
      assert.equal(await digits(number), "310");
    }));

  test("a number that gets shorter keeps its width and its units in place", () =>
    visit({}, async (page) => {
      await scrollTo(page, "#answer", 0.05);
      await page.locator("#answer astro-island:not([ssr])").waitFor({ state: "attached" });
      const number = page.locator("#answer [data-piece=number]");
      assert.equal(await digits(number), "1284");
      assert.equal(await number.locator(".sr-only").textContent(), "1,284");
      const box = await number.boundingBox();
      await page.getByRole("button", { name: "Request changes" }).click();
      await page.waitForTimeout(2200);
      assert.equal(await digits(number), "4");
      assert.equal(await number.locator(".sr-only").textContent(), "4");
      assert.deepEqual(await number.boundingBox(), box);
    }));

  test("a list starts in its first order and sorts itself", () =>
    visit({}, async (page) => {
      const order = () =>
        page.locator("#queue [data-was]").evaluateAll((rows) =>
          rows.toSorted((a, b) => a.getBoundingClientRect().top - b.getBoundingClientRect().top).map((r) => Number(r.dataset.was)),
        );
      assert.deepEqual(await order(), [0, 1, 2, 3, 4]);
      await scrollTo(page, "#queue");
      await page.waitForTimeout(1000);
      assert.deepEqual(await order(), [0, 3, 1, 2, 4]);
      assert.equal(await page.locator("#queue [data-reason]").first().evaluate((e) => getComputedStyle(e).opacity), "1");
    }));

  test("headings and commands come in when they arrive, and what the line uncovers when it crosses it", () =>
    visit({}, async (page) => {
      const clip = (selector) => page.locator(selector).first().evaluate((e) => getComputedStyle(e).clipPath);
      const half = "#answer [data-piece=heading] > :first-child";
      assert.match(await clip(half), /100%/);
      assert.match(await clip("#answer [data-piece=typed]"), /100%/);
      const mark = page.locator("#look [data-mark]");
      await scrollTo(page, "#look", 0.1);
      assert.equal(await mark.getAttribute("data-covered"), null);
      const box = await page.locator("#look [data-stage]").boundingBox();
      await page.mouse.click(1400, box.y + 40);
      await frames(page);
      assert.equal(await mark.getAttribute("data-covered"), "");
      await scrollTo(page, "#answer");
      await page.waitForTimeout(900);
      assert.doesNotMatch(await clip(half), /100%/);
      assert.doesNotMatch(await clip("#answer [data-piece=typed]"), /100%/);
      // Its box is as wide as the command, or the clip would cut it for good.
      assert.equal(await page.locator("#answer [data-piece=typed]").evaluate((e) => e.offsetWidth >= e.scrollWidth), true);
    }));

  test("turning on reduced motion ends what is waiting or running", () =>
    visit({}, async (page) => {
      await page.emulateMedia({ reducedMotion: "reduce" });
      await page.waitForTimeout(100);
      assert.equal(await page.locator("[data-arrive][data-motion]").count(), 0);
      assert.equal(await sliders(page), 5);
      near(await at(page, "#hero"), 50);
    }));

  test("nothing runs while nothing moves", () =>
    visit({}, async (page) => {
      await opened(page);
      const asked = await page.evaluate(async () => {
        let count = 0;
        const ask = window.requestAnimationFrame;
        window.requestAnimationFrame = (f) => (count++, ask(f));
        await new Promise((ok) => setTimeout(ok, 500));
        return count;
      });
      assert.equal(asked, 0);
    }));

  test("nothing scrolls sideways and nothing fails the accessibility check", async () => {
    for (const width of [1440, 768, 390])
      for (const colorScheme of ["light", "dark"])
        await visit({ viewport: { width, height: 900 }, colorScheme, reducedMotion: "reduce" }, async (page) => {
          assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
          const { violations } = await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"]).analyze();
          assert.deepEqual(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html.slice(0, 160)).join(" | ")}`), []);
        });
  });
});
