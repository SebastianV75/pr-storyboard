import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import { open } from "./browser.mjs";

// The hero of the published page: docs/LANDING.md, "1. Hero".
describe("hero", { concurrency: 4 }, () => {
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
  /** Where the line is, in percent. */
  const at = (page) =>
    page.locator("#hero [data-line-clip]").evaluate((e) => parseFloat(getComputedStyle(e).clipPath.split(" ").at(-1)));
  const frames = (page) => page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));
  const scrollTo = async (page, y) => {
    await page.evaluate((y) => scrollTo(0, y), y);
    await frames(page);
  };
  const near = (value, expected, room = 0.6) =>
    assert.ok(Math.abs(value - expected) <= room, `${value} should be about ${expected}`);
  const opened = (page) => page.waitForTimeout(1600);
  /** Slows what CSS moves, so a busy machine still finds the opening under way. */
  const slowed = async (page) => {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Animation.enable");
    await cdp.send("Animation.setPlaybackRate", { playbackRate: 0.1 });
    await page.reload({ waitUntil: "load" });
  };

  test("the whole comparison is in the first screen at 1440 x 900", () =>
    visit({}, async (page) => {
      await opened(page);
      near(await at(page), 50);
      // 4 invoices, 1,284 rows and a PDF button, without touching anything.
      for (const text of ["Nov 28", "1,284 rows, 212 kB", "Export PDF"]) {
        const box = await page.locator("#hero svg:visible text", { hasText: text }).boundingBox();
        assert.ok(box.x >= 720 && box.x + box.width <= 1440 && box.y + box.height <= 900, `${text}: ${JSON.stringify(box)}`);
      }
    }));

  for (const [width, height] of [
    [1440, 900],
    [768, 1024],
    [390, 844],
  ])
    test(`${width}: the stage starts in the first screen and touches both edges`, () =>
      visit({ viewport: { width, height } }, async (page) => {
        const box = await page.locator("#hero [data-stage]").boundingBox();
        assert.ok(box.y < height - 200, `it starts at ${box.y}`);
        assert.deepEqual([box.x, box.width], [0, width]);
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
      }));

  test("a narrow page is drawn under 600 px, not a slice of the wide one", async () => {
    for (const [width, drawn] of [
      [1440, "0 0 880 420"],
      [390, "0 0 390 420"],
    ])
      await visit({ viewport: { width, height: 844 } }, async (page) => {
        assert.equal(await page.locator("#hero [role=img] svg:visible").getAttribute("viewBox"), drawn);
        // Both export buttons, the filters and the count are there at any width.
        for (const text of ["Export CSV", "Export PDF", "Unpaid  ×", "Last 30 days  ×", "4 of 1,284", "Amount"])
          assert.ok((await page.locator("#hero svg:visible text", { hasText: text }).count()) > 0, `${width}: ${text}`);
      });
  });

  test("the diff is real text, in lines that never wrap, dark in both themes", async () => {
    for (const colorScheme of ["light", "dark"])
      await visit({ ...phone, colorScheme }, async (page) => {
        const diff = page.locator("#hero pre");
        assert.match(await diff.innerText(), /\+ {3}const rows = await db\.invoices\.findMany\(\)/);
        assert.match(await diff.innerText(), /<ExportPdf \/>/);
        assert.equal(await diff.evaluate((e) => getComputedStyle(e).backgroundColor), "rgb(18, 18, 18)");
        const heights = await diff.locator("code > span").evaluateAll((all) => [...new Set(all.map((e) => e.clientHeight))]);
        assert.deepEqual(heights, [18]);
        assert.equal(await page.getByRole("img", { name: /1,284 rows.*nobody asked for/ }).count(), 1);
      });
  });

  test("the line opens from the right once, and a scroll takes over from where it is", () =>
    visit({}, async (page) => {
      await slowed(page);
      assert.ok((await at(page)) > 60);
      await page.mouse.wheel(0, 30);
      await page.waitForTimeout(100);
      const taken = await at(page);
      assert.ok(taken > 70, `it goes on from where it was, not from its rest: ${taken}`);
      await opened(page);
      near(await at(page), taken, 0.1);
      await scrollTo(page, 0);
      await opened(page);
      assert.ok((await at(page)) <= taken + 0.1, "it doesn't open again");
    }));

  const line = (page) =>
    page.locator("[data-line-root]").evaluate((e) => ({
      opacity: Number(getComputedStyle(e).opacity),
      visible: getComputedStyle(e).visibility === "visible",
      // How far up from the bottom of the window it ends.
      short: parseFloat(e.style.clipPath.split(" ")[2] ?? "0"),
    }));

  for (const [width, height] of [
    [1440, 900],
    [1080, 1920],
    [2560, 1440],
  ])
    test(`${width} x ${height}: the shared line is whole when the page opens`, () =>
      visit({ viewport: { width, height } }, async (page) => {
        await opened(page);
        const { opacity, visible } = await line(page);
        assert.deepEqual([opacity, visible], [1, true]);
        assert.equal(await page.getByRole("slider").count(), 1);
      }));

  // Whatever the last section with a rest is: more of them come after the hero.
  test("the shared line stays whole over the comparisons, ends where they do, and comes back", () =>
    visit({}, async (page) => {
      await opened(page);
      const bottom = () => page.locator("[data-rest]").last().evaluate((e) => e.getBoundingClientRect().bottom);
      const end = await bottom();
      // The last one is taken where what follows is still too low to make the line leave.
      for (const y of [200, 400, Math.round(end - 860)]) {
        await scrollTo(page, y);
        const { opacity, visible, short } = await line(page);
        assert.deepEqual([opacity, visible], [1, true], `at ${y}`);
        near(short, Math.max(0, 900 - (await bottom())), 1);
      }
      await scrollTo(page, Math.round(end + 10));
      assert.equal((await line(page)).visible, false, "nothing is left of it under the last comparison");
      await scrollTo(page, 0);
      const { opacity, visible } = await line(page);
      assert.deepEqual([opacity, visible], [1, true], "it comes back");
    }));

  test("a drag during the opening takes the line, and it stays there", () =>
    visit({}, async (page) => {
      await slowed(page);
      assert.ok((await at(page)) > 60);
      const box = await page.locator("#hero [data-stage]").boundingBox();
      await page.mouse.click(box.width * 0.2, box.y + 100);
      await opened(page);
      near(await at(page), 20);
    }));

  test("the mouse takes it, and the scroll brings it back to its rest", () =>
    visit({}, async (page) => {
      await opened(page);
      const box = await page.locator("#hero [data-stage]").boundingBox();
      await page.mouse.move(box.x + box.width * 0.75, box.y + 100);
      await page.mouse.down();
      await page.mouse.move(box.x + box.width * 0.2, box.y + 120, { steps: 5 });
      await page.mouse.up();
      await frames(page);
      near(await at(page), 20);
      await scrollTo(page, 150);
      const onTheWay = await at(page);
      assert.ok(onTheWay > 25 && onTheWay < 48, `${onTheWay}`);
      await scrollTo(page, 0);
      assert.ok((await at(page)) >= onTheWay);
    }));

  test("the keyboard reaches one divider and moves it", () =>
    visit({}, async (page) => {
      await opened(page);
      const slider = page.getByRole("slider");
      assert.equal(await slider.count(), 1);
      for (let i = 0; i < 12 && !(await slider.evaluate((e) => e === document.activeElement)); i++) await page.keyboard.press("Tab");
      await page.keyboard.press("ArrowLeft");
      await frames(page);
      near(await at(page), 46);
      assert.equal(await slider.getAttribute("aria-valuetext"), "46% before, 54% after");
    }));

  test("narrow: the line goes on to 30% as the page scrolls, and comes back", () =>
    visit(phone, async (page) => {
      await opened(page);
      near(await at(page), 50);
      await scrollTo(page, 160);
      near(await at(page), 40, 1);
      await scrollTo(page, 320);
      near(await at(page), 30);
      await scrollTo(page, 0);
      await page.waitForTimeout(200);
      near(await at(page), 50);
    }));

  test("a finger takes it sideways, and still scrolls the page downwards", () =>
    visit(phone, async (page) => {
      await opened(page);
      const box = await page.locator("#hero [data-stage]").boundingBox();
      const cdp = await page.context().newCDPSession(page);
      const swipe = async (dx, dy) => {
        const [x, y] = [box.x + box.width / 2, box.y + 200];
        const send = (type, touchPoints) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints });
        await send("touchStart", [{ x, y }]);
        for (let i = 1; i <= 10; i++) {
          await send("touchMove", [{ x: x + (dx * i) / 10, y: y + (dy * i) / 10 }]);
          await page.waitForTimeout(16);
        }
        await send("touchEnd", []);
        await page.waitForTimeout(100);
      };
      await swipe(-100, 0);
      near(await at(page), 50 - (100 / 390) * 100, 1);
      await swipe(0, -120);
      assert.ok((await page.evaluate(() => scrollY)) > 40, "the page scrolls");
    }));

  test("narrow: the sentence about the sample goes under the stage", () =>
    visit(phone, async (page) => {
      const stage = await page.locator("#hero [data-stage]").boundingBox();
      const sentence = await page.getByText("In this sample").boundingBox();
      assert.ok(sentence.y >= stage.y + stage.height);
    }));

  test("with reduced motion, it stands at its rest and only the visitor moves it", () =>
    visit({ reducedMotion: "reduce" }, async (page) => {
      near(await at(page), 50);
      await scrollTo(page, 200);
      near(await at(page), 50);
      await page.locator("#hero").getByRole("slider").press("ArrowRight");
      await frames(page);
      near(await at(page), 54);
    }));

  test("without scripts, both sides can be read at the rest, and nothing that needs them is offered", () =>
    visit({ javaScriptEnabled: false }, async (page) => {
      near(await at(page), 50);
      assert.equal(await page.getByRole("slider").count(), 0);
      assert.equal(await page.locator("#hero [data-line-move] span:visible").count(), 2, "only the two labels");
      assert.ok(await page.locator("#hero pre").isVisible());
      assert.ok(await page.locator("#hero svg:visible text", { hasText: "Export PDF" }).isVisible());
      assert.equal(await page.getByText("Drag the line").isVisible(), false);
      assert.ok(await page.getByText("the diff looks fine and the checks pass").isVisible());
    }));

  test("what changed keeps its outline in high contrast", () =>
    visit({ forcedColors: "active" }, async (page) => {
      const strokes = await page
        .locator("#hero svg:visible [data-outline]")
        .evaluateAll((all) => all.map((e) => getComputedStyle(e).stroke));
      assert.equal(strokes.length, 2);
      assert.ok(strokes.every((s) => s !== "none"), strokes.join());
    }));
});
