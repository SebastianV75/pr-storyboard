import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import { open } from "./browser.mjs";

// The sections of the landing page that compare a list and a number. What is complete from the start is
// read on the built page. What moves needs the line, and runs on /components/sections.
describe("queue and numbers", { concurrency: 4 }, () => {
  let built;
  let dev;
  let moves;
  before(async () => {
    built = await open();
    dev = await open({}, "dev");
    moves = new URL("components/sections", dev.url).href;
    // The first visit compiles the page.
    await dev.page.goto(moves, { waitUntil: "networkidle" });
  });
  after(async () => {
    await built?.close();
    await dev?.close();
  });

  const still = (options, run) => visit(built, built.url, options, run);
  const moving = (options, run) => visit(dev, moves, options, run);

  async function visit(site, url, options, run) {
    const context = await site.browser.newContext({ viewport: { width: 1440, height: 900 }, ...options });
    const page = await context.newPage();
    page.setDefaultTimeout(8000);
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    try {
      await page.goto(url, { waitUntil: "networkidle" });
      await run(page);
      assert.deepEqual(errors, []);
    } finally {
      await context.close();
    }
  }

  const frames = (page) => page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));
  /** Leaves the top of something at a part of the height of the window. */
  const scrollTo = async (page, selector, part = 0.2) => {
    await page.locator(selector).evaluate((e, part) => scrollTo({ top: scrollY + e.getBoundingClientRect().top - innerHeight * part, behavior: "instant" }), part);
    await frames(page);
  };
  const toTop = async (page) => {
    await page.evaluate(() => scrollTo({ top: 0, behavior: "instant" }));
    await frames(page);
  };

  /** Whether something inside is on its way, moving and not only fading. */
  const running = (page, selector) => page.locator(selector).evaluate((e) => e.getAnimations({ subtree: true }).some((a) => a.transitionProperty === "transform"));

  /** The places of the rows in the first order, from top to bottom as they are drawn. */
  const order = (page) =>
    page.locator("#queue [data-was]").evaluateAll((rows) =>
      rows.toSorted((a, b) => a.getBoundingClientRect().top - b.getBoundingClientRect().top).map((r) => Number(r.dataset.was)),
    );
  const reasons = (page) => page.locator("#queue [data-reason]").evaluateAll((all) => all.map((e) => getComputedStyle(e).opacity).join());
  const FIRST = [0, 1, 2, 3, 4];
  const SORTED = [0, 3, 1, 2, 4];

  /** The digits that show, by where their columns are. */
  const digits = (page) =>
    page.locator("#numbers [data-digit]").evaluateAll((cells) =>
      cells.map((cell) => {
        const column = cell.lastElementChild;
        if (!column || getComputedStyle(cell).opacity === "0") return "";
        return Math.round(-new DOMMatrix(getComputedStyle(column).transform).m42 / (column.offsetHeight / 11));
      }).join(""),
    );

  test("both sides of the queue hold the same five pull requests", () =>
    still({}, async (page) => {
      const titles = await page.locator("#queue ol li").allTextContents();
      const sorted = await page.locator("#queue [data-was]").evaluateAll((rows) =>
        rows.toSorted((a, b) => Number(a.dataset.was) - Number(b.dataset.was)).map((r) => r.querySelector("p span").textContent),
      );
      assert.equal(titles.length, 5);
      assert.deepEqual(sorted, titles);
    }));

  test("the queue starts as the titles, sorts itself on arrival and then says why", () =>
    moving({}, async (page) => {
      assert.deepEqual(await order(page), FIRST);
      assert.equal(await reasons(page), "0,0,0,0,0");
      await scrollTo(page, "#queue [data-sort]", 0.7);
      assert.ok(await running(page, "#queue [data-sort]"), "the rows don't move by themselves");
      await page.waitForTimeout(1100);
      assert.deepEqual(await order(page), SORTED);
      assert.equal(await reasons(page), "1,1,1,1,1");
      // It doesn't happen again.
      await toTop(page);
      await scrollTo(page, "#queue [data-sort]", 0.7);
      assert.deepEqual(await order(page), SORTED);
    }));

  test("the queue keeps sorting while the line is dragged", () =>
    moving({}, async (page) => {
      await scrollTo(page, "#queue [data-sort]", 0.7);
      const box = await page.locator("#queue [data-stage]").boundingBox();
      await page.mouse.move(700, box.y + 40);
      await page.mouse.down();
      // All the way to the right, over the whole list. Covered is not out of sight.
      await page.mouse.move(1430, box.y + 40, { steps: 5 });
      await frames(page);
      await page.mouse.move(300, box.y + 40, { steps: 5 });
      await page.mouse.up();
      assert.equal(await page.locator("#queue [data-sort]").getAttribute("data-motion"), "playing");
      await page.waitForTimeout(1100);
      assert.deepEqual(await order(page), SORTED);
    }));

  test("the queue jumps to its end when it goes out of sight halfway", () =>
    moving({}, async (page) => {
      await scrollTo(page, "#queue [data-sort]", 0.7);
      assert.equal(await page.locator("#queue [data-sort]").getAttribute("data-motion"), "playing");
      await toTop(page);
      await page.locator("#queue [data-sort]:not([data-motion])").waitFor({ state: "attached" });
      assert.deepEqual(await order(page), SORTED);
    }));

  test("the number waits at 840, rolls to 310 once, and always reads as 310", () =>
    moving({}, async (page) => {
      const number = page.locator("#numbers [data-piece=number]");
      assert.equal(await digits(page), "840");
      assert.equal(await number.locator(".sr-only").textContent(), "310");
      await scrollTo(page, "#numbers [data-piece=number]", 0.7);
      assert.ok(await running(page, "#numbers [data-piece=number]"), "the digits don't roll");
      await page.waitForTimeout(1100);
      assert.equal(await digits(page), "310");
      await toTop(page);
      await page.locator("#numbers [data-piece=number]:not([data-motion])").waitFor({ state: "attached" });
      await scrollTo(page, "#numbers [data-piece=number]", 0.7);
      assert.equal(await digits(page), "310");
    }));

  test("the number jumps to 310 when it goes out of sight halfway", () =>
    moving({}, async (page) => {
      await scrollTo(page, "#numbers [data-piece=number]", 0.7);
      await toTop(page);
      await page.locator("#numbers [data-piece=number]:not([data-motion])").waitFor({ state: "attached" });
      assert.equal(await digits(page), "310");
    }));

  for (const [name, options] of [
    ["with reduced motion", { reducedMotion: "reduce" }],
    ["without scripts", { javaScriptEnabled: false }],
  ])
    test(`${name}, the order and the numbers are final from the start`, () =>
      still(options, async (page) => {
        assert.deepEqual(await order(page), SORTED);
        assert.equal(await reasons(page), "1,1,1,1,1");
        assert.equal(await digits(page), "310");
      }));

  /** Where a text starts and ends, in percent of its stage. */
  const span = (page, selector) =>
    page.locator(selector).evaluate((e) => {
      const stage = e.closest("[data-stage]").getBoundingClientRect();
      const range = document.createRange();
      range.selectNodeContents(e);
      const { left, right } = range.getBoundingClientRect();
      return [((left - stage.left) / stage.width) * 100, ((right - stage.left) / stage.width) * 100];
    });

  // On a narrow screen the line of a stage crosses it as it comes up, over what is about to move.
  for (const [width, height] of [
    [390, 844],
    [768, 900],
  ])
    test(`${width}: what moves waits until the line has crossed it`, () =>
      moving({ viewport: { width, height } }, async (page) => {
        for (const [piece, content] of [
          ["#queue [data-sort]", "#queue [data-was] > svg"],
          ["#numbers [data-piece=number]", "#numbers [data-piece=number]"],
        ]) {
          await scrollTo(page, piece, 0.95);
          let state;
          for (let i = 0; i < 80 && state !== "playing"; i++) {
            await page.mouse.wheel(0, 16);
            await frames(page);
            await frames(page);
            state = await page.locator(piece).getAttribute("data-motion");
          }
          assert.equal(state, "playing", `${piece} never arrives`);
          const line = await page.locator(piece).evaluate((e) => e.closest("[data-stage]").querySelector("[data-line-move]").getBoundingClientRect().left);
          const left = await page.locator(content).first().evaluate((e) => e.getBoundingClientRect().left);
          assert.ok(line <= left + 1, `${piece} starts with the line at ${line}, past it at ${left}`);
        }
      }));

  for (const width of [390, 360, 320])
    test(`${width}: with large text, nothing of the queue is cut`, () =>
      still({ viewport: { width, height: 800 }, reducedMotion: "reduce" }, async (page) => {
        await page.addStyleTag({ content: "html { font-size: 24px }" });
        await frames(page);
        const over = await page.locator("#queue [data-stage]").evaluate((stage) => {
          const bottom = stage.getBoundingClientRect().bottom;
          return Math.max(...[...stage.querySelectorAll("li, [data-sort] + p")].map((e) => e.getBoundingClientRect().bottom - bottom));
        });
        assert.ok(over <= 0.5, `${over} px are cut`);
      }));

  test("rows that wait don't overlap after the window changes size", () =>
    moving({}, async (page) => {
      await page.setViewportSize({ width: 360, height: 900 });
      await page.waitForTimeout(300);
      assert.equal(await page.locator("#queue [data-sort]").getAttribute("data-motion"), "waiting");
      const boxes = await page.locator("#queue [data-was]").evaluateAll((rows) => rows.map((r) => r.getBoundingClientRect().toJSON()).toSorted((a, b) => a.top - b.top));
      for (let i = 1; i < boxes.length; i++) assert.ok(boxes[i].top >= boxes[i - 1].bottom - 0.5, `rows overlap by ${boxes[i - 1].bottom - boxes[i].top} px`);
    }));

  // The line is drawn down to the end of the last section with a rest, so it would cross one without.
  test("no section without a rest stands between two that have one", () =>
    still({}, async (page) => {
      const rests = await page.locator("main section[id]").evaluateAll((all) => all.map((e) => ("rest" in e.dataset ? "1" : "0")).join(""));
      assert.match(rests, /^1+0+$/);
    }));

  test("each number says which side it is on", () =>
    still({}, async (page) => {
      const [was, is] = await page.locator("#numbers [data-stage] p").allTextContents();
      assert.match(was, /^\s*Before: 840/);
      assert.match(is, /^\s*After: /);
    }));

  for (const width of [1440, 901, 768, 390, 320])
    test(`${width}: with the line at rest, what has to be read is on its side of it`, () =>
      still({ viewport: { width, height: 900 }, reducedMotion: "reduce" }, async (page) => {
        const wide = width > 900;
        const [queue, numbers] = wide ? [38, 73] : [4, 58];
        for (const selector of ["#queue [data-was]", "#queue [data-was] > div > p:last-child"])
          for (const row of await page.locator(selector).all()) {
            const [left, right] = await row.evaluate((e) => {
              const stage = e.closest("[data-stage]").getBoundingClientRect();
              const box = e.getBoundingClientRect();
              return [((box.left - stage.left) / stage.width) * 100, ((box.right - stage.left) / stage.width) * 100];
            });
            assert.ok(left >= queue && right <= 100.1, `a row goes from ${left} to ${right}`);
          }
        // Nothing of a title or a reason is cut, at the sides or at the bottom.
        const room = await page.locator("#queue [data-stage]").evaluate((e) => e.getBoundingClientRect().bottom - e.querySelector("[data-sort] + p").getBoundingClientRect().bottom);
        assert.ok(room >= 0, `the list is ${-room} px taller than its stage`);
        for (const text of await page.locator("#queue [data-was] p, #queue [data-was] p span").all())
          assert.ok(await text.evaluate((e) => e.scrollWidth <= e.clientWidth + 1), await text.textContent());
        const [, before] = await span(page, "#numbers [data-stage] > div:first-child p > .type-metric");
        assert.ok(before <= numbers, `840 ends at ${before}`);
        const [left, right] = await span(page, "#numbers [data-piece=number]");
        assert.ok(left >= numbers && right <= 100, `310 goes from ${left} to ${right}`);
        if (wide) for (const title of await page.locator("#queue ol li").all()) {
          const [, end] = await title.evaluate((e) => {
            const range = document.createRange();
            range.selectNodeContents(e);
            const stage = e.closest("[data-stage]").getBoundingClientRect();
            return [0, ((range.getBoundingClientRect().right - stage.left) / stage.width) * 100];
          });
          assert.ok(end <= queue, `a title ends at ${end}`);
        }
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
        // Where each stage has its own handle, it stands over nothing that has to be read.
        for (const [id, selector] of [["#queue", "#queue [data-was] > svg"], ["#numbers", "#numbers [data-piece=number]"]]) {
          const handle = await page.locator(`${id} [data-line-move] > div:last-child span`).first().boundingBox();
          for (const e of await page.locator(selector).all()) {
            const box = await e.boundingBox();
            const apart = box.x >= handle.x + handle.width || box.y >= handle.y + handle.height || box.y + box.height <= handle.y;
            assert.ok(apart, `the handle of ${id} is over ${selector}`);
          }
        }
      }));
});
