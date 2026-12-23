import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import { open } from "./browser.mjs";

// The sections of the landing page that answer, compare a list and compare a number. What is complete
// from the start is read on the built page. What moves runs on /components/sections.
describe("answer, queue and numbers", { concurrency: 4 }, () => {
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

  /** Where the line of the answer is, in percent. */
  const line = (page) =>
    page.locator("#answer [data-line-clip]").evaluate((e) => parseFloat(getComputedStyle(e).clipPath.split(" ").at(-1)));
  const near = (value, expected, room = 0.6) => assert.ok(Math.abs(value - expected) <= room, `${value} should be about ${expected}`);
  const label = (page) => page.locator("#answer [data-line-move] > span").nth(1).textContent();
  const status = (page) => page.locator("#answer [role=status]").textContent();
  const terminal = (page) => page.locator("#answer [role=group]").innerText();
  /** The numbers of the file of the second revision, as they are read aloud and as they show. */
  const file = (page) =>
    page.locator("#answer [data-line-clip] [data-piece=number]").evaluateAll((all) =>
      all.map((e) => {
        const shown = [...e.querySelectorAll("[data-digit]")].map((cell) => {
          const column = cell.lastElementChild;
          if (getComputedStyle(cell).opacity === "0") return "";
          if (!column) return cell.textContent;
          return Math.round(-new DOMMatrix(getComputedStyle(column).transform).m42 / (column.offsetHeight / 11));
        });
        return `${e.querySelector(".sr-only").textContent} ${shown.join("")}`;
      }),
    );
  const FIRST_FILE = ["1,284 1,284", "212 212"];
  const SECOND_FILE = ["4 4", "1 1"];
  const landed = (page, timeout) =>
    page.waitForFunction(() => document.querySelectorAll("#answer [data-line-move] > span")[1].textContent === "Revision 2", null, { timeout });
  const hydrated = (page) => page.locator("#answer astro-island:not([ssr])").waitFor({ state: "attached" });
  const toAnswer = async (page) => {
    await hydrated(page);
    await scrollTo(page, "#answer [data-stage]", 0.15);
    // The first command has typed itself.
    await page.waitForTimeout(800);
  };
  const button = (page, name) => page.getByRole("button", { name });
  /** Writes down where the line goes. */
  const record = (page) =>
    page.evaluate(() => {
      const clip = document.querySelector("#answer [data-line-clip]");
      window.path = [];
      const look = () => {
        window.path.push(parseFloat(getComputedStyle(clip).clipPath.split(" ").at(-1)));
        requestAnimationFrame(look);
      };
      look();
    });

  test("a request is answered, and the second revision arrives while the line covers it", () =>
    moving({}, async (page) => {
      await toAnswer(page);
      assert.equal(await label(page), "Waiting for revision 2");
      assert.deepEqual(await file(page), FIRST_FILE);
      // Every digit that shows has room of its own, before anything is sent.
      const shown = await page.locator("#answer [data-line-clip] [data-digit]").evaluateAll((all) =>
        all.filter((e) => getComputedStyle(e).opacity === "1").map((e) => e.getBoundingClientRect().width),
      );
      assert.equal(shown.length, 8); // "1,284" and "212", the comma too
      assert.ok(shown.every((width) => width > 0), `digits are ${shown} px wide`);
      assert.equal(await status(page), "");
      assert.doesNotMatch(await terminal(page), /changes|Added/);
      await record(page);
      await button(page, /Request changes/).click();
      assert.ok(await button(page, "Start over").evaluate((e) => e === document.activeElement));
      assert.match(await terminal(page), /waiting\s+changes\s+Remove the PDF export/);
      assert.doesNotMatch(await terminal(page), /Added/);
      await landed(page);
      await page.waitForTimeout(1100);
      assert.ok(Math.max(...(await page.evaluate(() => window.path))) > 99, "the line didn't cover the right side");
      near(await line(page), 44);
      assert.match(await terminal(page), /Added harbor-web #482, revision 2\. 2 parts changed\./);
      assert.deepEqual(await file(page), SECOND_FILE);
      assert.equal(await status(page), "Revision 2. 4 rows, 1 kB.");
      // A place the value doesn't use takes no room in the sentence.
      const empty = await page.locator("#answer [data-line-clip] [data-digit]").evaluateAll((all) =>
        all.filter((e) => getComputedStyle(e).opacity === "0").map((e) => e.getBoundingClientRect().width),
      );
      assert.deepEqual(empty, [0, 0, 0, 0, 0, 0]);
    }));

  test("start over cancels what is on its way and resets at once", () =>
    moving({}, async (page) => {
      await toAnswer(page);
      await button(page, /Request changes/).click();
      // In the middle of the wipe.
      await page.waitForFunction(() => parseFloat(getComputedStyle(document.querySelector("#answer [data-line-clip]")).clipPath.split(" ").at(-1)) > 60);
      await button(page, "Start over").click();
      await frames(page);
      near(await line(page), 44);
      await page.waitForTimeout(1500);
      near(await line(page), 44);
      assert.equal(await label(page), "Waiting for revision 2");
      assert.deepEqual(await file(page), FIRST_FILE);
      assert.equal(await status(page), "");
      assert.doesNotMatch(await terminal(page), /changes|Added/);
    }));

  test("dragging during the sequence takes the line and shows the second revision at once", () =>
    moving({}, async (page) => {
      await toAnswer(page);
      await button(page, /Request changes/).click();
      const box = await page.locator("#answer [data-stage]").boundingBox();
      await page.mouse.move(900, box.y + 300);
      await page.mouse.down();
      await page.mouse.move(1100, box.y + 300, { steps: 4 });
      await page.mouse.up();
      await frames(page);
      assert.equal(await label(page), "Revision 2");
      assert.deepEqual(await file(page), SECOND_FILE);
      assert.match(await terminal(page), /Added/);
      await page.waitForTimeout(2500);
      near(await line(page), (1100 / 1440) * 100);
    }));

  test("off screen, the sequence is at its end", () =>
    moving({}, async (page) => {
      await toAnswer(page);
      await button(page, /Request changes/).click();
      await toTop(page);
      await landed(page, 800);
      assert.deepEqual(await file(page), SECOND_FILE);
    }));

  test("the first command types on arrival, and sending finishes it", () =>
    moving({}, async (page) => {
      await hydrated(page);
      const command = page.locator("#answer [data-piece=typed]").first();
      assert.equal(await command.getAttribute("data-motion"), "waiting");
      await scrollTo(page, "#answer [data-stage]", 0.15);
      await button(page, /Request changes/).click();
      await frames(page);
      assert.equal(await command.getAttribute("data-motion"), "playing");
      assert.equal(await command.evaluate((e) => e.getAnimations().length), 0);
      assert.match(await terminal(page), /--wait 600\s+waiting\s+changes/);
    }));

  test("Ctrl Enter sends, and a double click or a key held down counts once", () =>
    moving({}, async (page) => {
      await toAnswer(page);
      await page.getByRole("textbox").press("Control+Enter");
      assert.ok(await button(page, "Start over").isVisible());
      await button(page, "Start over").dblclick();
      assert.ok(await button(page, /Request changes/).isVisible());
      await button(page, /Request changes/).dblclick();
      assert.ok(await button(page, "Start over").isVisible());
      await button(page, "Start over").focus();
      for (let i = 0; i < 4; i++) await page.keyboard.down("Enter");
      await page.keyboard.up("Enter");
      assert.ok(await button(page, /Request changes/).isVisible());
    }));

  test("on a narrow screen the request is above the terminal", () =>
    moving({ viewport: { width: 390, height: 844 }, hasTouch: true }, async (page) => {
      await hydrated(page);
      await scrollTo(page, "#answer [data-stage]", 0.3);
      assert.equal(await page.getByRole("textbox").count(), 1);
      const form = await page.getByRole("textbox").boundingBox();
      const stage = await page.locator("#answer [data-stage]").boundingBox();
      assert.ok(form.y + form.height < stage.y);
      await button(page, /Request changes/).tap();
      await landed(page);
      await page.waitForTimeout(1100);
      assert.deepEqual(await file(page), SECOND_FILE);
    }));

  // The form is above the stage there, so it can be used while the line still covers what answers it.
  for (const [width, height] of [
    [390, 844],
    [768, 1024],
    [320, 640],
  ])
    test(`${width}: sending brings the stage up, and nothing answers behind its line or under the fold`, () =>
      moving({ viewport: { width, height }, hasTouch: true }, async (page) => {
        await hydrated(page);
        await scrollTo(page, "#request-narrow + button", 0.6);
        // What has printed stays printed, though the terminal had not arrived yet.
        await page.evaluate(() => {
          const waiting = document.querySelector("#answer [role=group] p:nth-child(2)");
          window.hid = false;
          new MutationObserver(() => (window.hid ||= waiting.classList.contains("invisible"))).observe(waiting, { attributes: true });
        });
        await button(page, /Request changes/).tap();
        await landed(page);
        await page.waitForTimeout(1100);
        const seen = await page.locator("#answer [data-stage]").evaluate((stage) => {
          const lines = [...stage.querySelectorAll("[role=group] p")].map((e) => e.getBoundingClientRect().left);
          return {
            line: stage.querySelector("[data-line-move]").getBoundingClientRect().left,
            text: Math.min(...lines),
            under: stage.querySelector("[role=group] + div").getBoundingClientRect().bottom - innerHeight,
            hid: window.hid,
          };
        });
        assert.ok(seen.line <= seen.text + 1, `the line is at ${seen.line}, past the text at ${seen.text}`);
        assert.ok(seen.under <= 1, `${seen.under} px of the file are under the fold`);
        assert.equal(seen.hid, false);
      }));

  test("asking for less motion halfway ends the sequence", () =>
    moving({}, async (page) => {
      await toAnswer(page);
      await button(page, /Request changes/).click();
      await page.emulateMedia({ reducedMotion: "reduce" });
      await landed(page, 500);
      assert.deepEqual(await file(page), SECOND_FILE);
    }));

  test("in view when the page opens, it is already answered", () =>
    visit(dev, `${moves}#answer`, {}, async (page) => {
      await hydrated(page);
      await frames(page);
      assert.equal(await label(page), "Revision 2");
      assert.deepEqual(await file(page), SECOND_FILE);
    }));

  test("the room of an empty column is taken back in one step, not animated", () =>
    moving({}, async (page) => {
      await toAnswer(page);
      await button(page, /Request changes/).click();
      const number = "#answer [data-line-clip] [data-fit]";
      await page.waitForFunction((s) => document.querySelector(s).dataset.motion === "playing", number);
      const times = await page
        .locator(number)
        .first()
        .evaluate((e) => e.getAnimations({ subtree: true }).filter((a) => a.transitionProperty === "max-width").map((a) => a.effect.getTiming().duration));
      assert.ok(times.length > 0 && times.every((time) => time === 0), `max-width runs for ${times}`);
    }));

  test("with reduced motion the second revision simply appears", () =>
    still({ reducedMotion: "reduce" }, async (page) => {
      await toAnswer(page);
      assert.equal(await label(page), "Waiting for revision 2");
      await record(page);
      await button(page, /Request changes/).click();
      await landed(page);
      assert.equal(new Set(await page.evaluate(() => window.path)).size, 1);
      assert.deepEqual(await file(page), SECOND_FILE);
      assert.equal(await status(page), "Revision 2. 4 rows, 1 kB.");
    }));

  test("without scripts the answer is complete, and nothing offers to send it", () =>
    still({ javaScriptEnabled: false }, async (page) => {
      assert.equal(await label(page), "Revision 2");
      assert.match(await terminal(page), /--wait 600\s+waiting\s+changes[\s\S]*twoup add …\s+Added harbor-web #482, revision 2/);
      assert.deepEqual(await file(page), SECOND_FILE);
      assert.equal(await page.locator("#answer button:visible").count(), 0);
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

  for (const width of [901, 390, 320])
    test(`${width}: with large text, nothing of the button, the terminal or its file is cut`, () =>
      still({ viewport: { width, height: 800 }, reducedMotion: "reduce" }, async (page) => {
        await page.addStyleTag({ content: "html { font-size: 24px }" });
        await frames(page);
        const over = await page.locator("#answer [role=group]").evaluate((terminal) => {
          const stage = terminal.closest("[data-stage]").getBoundingClientRect();
          const file = terminal.nextElementSibling;
          const button = [...document.querySelectorAll("#answer button[type=submit]")].find((e) => e.offsetWidth);
          return [
            terminal.scrollHeight - terminal.clientHeight,
            terminal.scrollWidth - terminal.clientWidth,
            file.scrollHeight - file.clientHeight,
            file.getBoundingClientRect().bottom - stage.bottom,
            // Past the screen, or under the shared line at its rest.
            button.getBoundingClientRect().right - (innerWidth > 900 ? innerWidth * 0.44 : innerWidth),
          ];
        });
        assert.ok(over.every((px) => px <= 0.5), `${over} px are cut`);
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
        // The whole terminal fits above the file.
        const cut = await page.locator("#answer [role=group]").evaluate((e) => e.scrollHeight - e.clientHeight);
        assert.ok(cut <= 0, `${cut} px of the terminal are cut`);
        // The line at rest doesn't cross the sentence under the stage.
        if (wide) {
          const end = await page.locator("#answer p", { hasText: "A sample with" }).evaluate((e) => {
            const range = document.createRange();
            range.selectNodeContents(e);
            return range.getBoundingClientRect().right;
          });
          assert.ok(end <= width * 0.44, `the note ends at ${end}`);
        } else {
          // The two files stand in the same place, so the line compares them.
          const [was, is] = await page.locator("#answer [data-stage]").getByText("invoices.csv").evaluateAll((all) => all.map((e) => e.getBoundingClientRect().x));
          assert.ok(was !== undefined && was === is, `the files are at ${was} and ${is}`);
        }
        const [terminalLeft] = await span(page, "#answer [role=group] p:last-child");
        assert.ok(terminalLeft >= (wide ? 44 : 4), `the terminal starts at ${terminalLeft}`);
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
        for (const [id, selector] of [["#answer", "#answer [role=group] p"], ["#queue", "#queue [data-was] > svg"], ["#numbers", "#numbers [data-piece=number]"]]) {
          const handle = await page.locator(`${id} [data-line-move] > div:last-child span`).first().boundingBox();
          for (const e of await page.locator(selector).all()) {
            const box = await e.boundingBox();
            const apart = box.x >= handle.x + handle.width || box.y >= handle.y + handle.height || box.y + box.height <= handle.y;
            assert.ok(apart, `the handle of ${id} is over ${selector}`);
          }
        }
      }));
});
