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

const seam = (page) =>
  page.locator("[data-hero]").evaluate((e) => parseFloat(getComputedStyle(e).getPropertyValue("--split")));
const focused = (page) =>
  page.evaluate(
    () => document.activeElement?.textContent || document.activeElement?.getAttribute("aria-label"),
  );

async function tabTo(page, name) {
  for (let i = 0; i < 40; i++) {
    await page.keyboard.press("Tab");
    if ((await focused(page))?.startsWith(name)) return;
  }
  assert.fail(`Tab never reached ${name}`);
}

describe("site", { concurrency: 4 }, () => {
  test("the demo works with only the keyboard", async () => {
    await visit({}, async (page) => {
      await tabTo(page, "Divider");
      await page.keyboard.press("ArrowRight");
      assert.equal(await seam(page), 54);
      await page.keyboard.press("End");
      assert.equal(await seam(page), 100);
      await page.keyboard.press("b");
      assert.equal(await seam(page), 0);

      await page.keyboard.press("End");
      await tabTo(page, "2 parts changed");
      await page.keyboard.press("Enter");
      assert.ok((await seam(page)) < 61, "the part that changed is uncovered");

      await page.keyboard.press("r");
      await page.waitForFunction(() => document.activeElement?.tagName === "TEXTAREA");
      await page.keyboard.press("Control+a");
      await page.keyboard.type("Rename the button.\nKeep it short, abn r z.");
      await page.keyboard.press("Control+Enter");
      const answer = page.getByLabel("What the agent reads");
      await answer.waitFor();
      assert.match(await answer.innerText(), /changes\nRename the button\.\n {2}Keep it short/);

      await page.keyboard.press("z");
      await page.waitForFunction(() => document.activeElement?.textContent?.startsWith("Request changes"));
      await page.keyboard.press("a");
      await answer.waitFor();
      assert.match(await answer.innerText(), /approved/);
    });
  });

  test("the agent comes back with a second revision, and it can be approved", async () => {
    await visit({}, async (page) => {
      const stage = page.locator("[data-hero] [data-stage]");
      await tabTo(page, "Request changes");
      await page.keyboard.press("r");
      await page.waitForFunction(() => document.activeElement?.tagName === "TEXTAREA");
      await page.keyboard.press("Control+Enter");
      const answer = page.getByLabel("What the agent reads");
      await answer.getByRole("button", { name: "Undo" }).waitFor();
      assert.match(await answer.innerText(), /Remove the PDF export/);
      assert.equal(await stage.getByText("Export PDF").count(), 1);
      const before = await answer.boundingBox();

      await answer.getByRole("button", { name: "Approve" }).waitFor();
      assert.match(await answer.innerText(), /revision 2\. 2 parts changed/);
      assert.equal(await stage.getByText("Export PDF").count(), 0);
      assert.equal(await stage.getByText("4 rows, 1 kB").count(), 1);
      assert.equal((await answer.boundingBox()).height, before.height, "nothing jumps");
      assert.equal(await focused(page).then((t) => t.includes("twoup reply")), true, "focus stays");

      await page.keyboard.press("a");
      await page.getByText("merging on GitHub is still up to you").waitFor();
      await page.getByRole("button", { name: "Start over" }).click();
      assert.equal(await stage.getByText("Export PDF").count(), 1);
    });
  });

  test("an undone request brings no second revision", async () => {
    await visit({}, async (page) => {
      await tabTo(page, "Request changes");
      await page.keyboard.press("r");
      await page.waitForFunction(() => document.activeElement?.tagName === "TEXTAREA");
      await page.keyboard.press("Control+Enter");
      await page.getByRole("button", { name: "Undo" }).click();
      await page.waitForTimeout(2200);
      assert.equal(await page.locator("[data-hero] [data-stage]").getByText("Export PDF").count(), 1);
    });
  });

  test("a double click or a late one decides nothing", async () => {
    await visit({ viewport: { width: 1440, height: 1200 } }, async (page) => {
      const answer = page.getByLabel("What the agent reads");
      await page.getByRole("button", { name: "Request changes" }).click();
      await page.getByRole("button", { name: "Send", exact: true }).dblclick();
      const undo = await answer.getByRole("button", { name: "Undo" }).boundingBox();
      await page.mouse.move(undo.x + 20, undo.y + 20);
      // The click lands in the same frame in which Approve takes the place of Undo.
      await page.evaluate(
        ([x, y]) =>
          new Promise((done) => {
            new MutationObserver((_, o) => {
              const button = document.elementFromPoint(x, y)?.closest("button");
              if (!button?.textContent.startsWith("Approve")) return;
              o.disconnect();
              button.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail: 1 }));
              done();
            }).observe(document.querySelector("[data-hero]"), { childList: true, subtree: true });
          }),
        [undo.x + 20, undo.y + 20],
      );
      await page.waitForTimeout(600);
      assert.match(await answer.innerText(), /revision 2/, "still waiting for a decision");
      await page.mouse.click(undo.x + 20, undo.y + 20);
      await page.getByText("merging on GitHub is still up to you").waitFor();
    });
  });

  test("the shortcuts keep working when Undo leaves with the focus", async () => {
    await visit({}, async (page) => {
      await page.getByRole("button", { name: "Request changes" }).click();
      await page.keyboard.press("Control+Enter");
      await page.getByRole("button", { name: "Undo" }).focus();
      await page.getByLabel("What the agent reads").getByRole("button", { name: "Approve" }).waitFor();
      await page.keyboard.press("a");
      await page.getByText("merging on GitHub is still up to you").waitFor();
    });
  });

  test("the Enter that opens the request writes nothing in it", async () => {
    await visit({}, async (page) => {
      await tabTo(page, "Request changes");
      await page.keyboard.down("Enter");
      await page.waitForFunction(() => document.activeElement?.tagName === "TEXTAREA");
      await page.keyboard.down("Enter");
      await page.keyboard.down("Enter");
      await page.keyboard.up("Enter");
      assert.match(await page.locator("textarea").inputValue(), /1,284\.$/);
      await page.keyboard.press("Enter");
      assert.match(await page.locator("textarea").inputValue(), /1,284\.\n$/);
    });
  });

  test("Escape leaves the request and gives focus back", async () => {
    await visit({}, async (page) => {
      await tabTo(page, "Request changes");
      await page.keyboard.press("r");
      await page.waitForFunction(() => document.activeElement?.tagName === "TEXTAREA");
      await page.keyboard.press("Escape");
      await page.waitForFunction(() => document.activeElement?.textContent?.startsWith("Request changes"));
    });
  });

  test("without scripts it keeps the system's theme and offers nothing that can't work", async () => {
    for (const [colorScheme, background] of [
      ["dark", "rgb(10, 10, 10)"],
      ["light", "rgb(242, 242, 239)"],
    ]) {
      await visit({ javaScriptEnabled: false, colorScheme }, async (page) => {
        assert.equal(await page.locator("html").evaluate((e) => getComputedStyle(e).backgroundColor), background);
        assert.equal(await page.locator("[data-hero] button:visible").count(), 0);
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

  test("letters do nothing outside the demo", async () => {
    await visit({}, async (page) => {
      await page.keyboard.press("a");
      assert.equal(await page.getByLabel("What the agent reads").count(), 0);
    });
  });

  test("the ends of the seam keep everything in place and in view", async () => {
    await visit({}, async (page) => {
      const stage = page.locator("[data-hero] [data-stage]");
      for (const [end, name] of [
        ["End", "After"],
        ["Home", "Before"],
      ]) {
        await page.locator("[data-hero] input[type=range]").focus();
        await page.keyboard.press(end);
        await tabTo(page, name);
        assert.equal(await stage.evaluate((e) => e.scrollLeft), 0);
        const [box, tag] = [await stage.boundingBox(), await page.locator(":focus").boundingBox()];
        assert.ok(tag.x >= box.x && tag.x + tag.width <= box.x + box.width, `${name} is in view`);
      }
    });
  });

  test("shortcuts work after dragging, and a held key counts once", async () => {
    await visit({ viewport: { width: 1440, height: 1200 } }, async (page) => {
      const box = await page.locator("[data-outline]").last().boundingBox();
      await page.mouse.move(box.x + 60, box.y + 8);
      await page.mouse.down();
      await page.mouse.move(box.x - 200, box.y + 200, { steps: 4 });
      await page.mouse.up();
      assert.equal(await page.evaluate(() => getSelection().toString()), "");
      await page.keyboard.down("r");
      await page.waitForFunction(() => document.activeElement?.tagName === "TEXTAREA");
      await page.keyboard.down("r");
      await page.keyboard.down("r");
      await page.keyboard.up("r");
      await page.keyboard.type("rr");
      assert.match(await page.locator("textarea").inputValue(), /1,284\.rr$/);
    });
  });

  test("the seam follows the mouse", async () => {
    await visit({ viewport: { width: 1440, height: 1200 } }, async (page) => {
      const box = await page.locator("[data-hero] [data-stage]").boundingBox();
      const y = box.y + 200;
      await page.mouse.move(box.x + box.width / 2, y);
      await page.mouse.down();
      await page.mouse.move(box.x + box.width / 4, y, { steps: 4 });
      await page.mouse.up();
      assert.ok(Math.abs((await seam(page)) - 25) < 1);
      await page.mouse.move(box.x + box.width / 2, y);
      assert.ok(Math.abs((await seam(page)) - 25) < 1, "it stays when the button is up");
    });
  });

  test("on touch, sideways moves the seam and up or down scrolls", async () => {
    await visit({ viewport: { width: 360, height: 740 }, hasTouch: true, isMobile: true }, async (page) => {
      const stage = page.locator("[data-hero] [data-stage]");
      await stage.scrollIntoViewIfNeeded();
      const cdp = await page.context().newCDPSession(page);
      const swipe = async (dx, dy) => {
        const box = await stage.boundingBox();
        const [x, y] = [box.x + box.width / 2, box.y + 120];
        const send = (type, p) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: p });
        await send("touchStart", [{ x, y }]);
        for (let i = 1; i <= 10; i++) {
          await send("touchMove", [{ x: x + (dx * i) / 10, y: y + (dy * i) / 10 }]);
          await page.waitForTimeout(16);
        }
        await send("touchEnd", []);
        await page.waitForTimeout(100);
      };
      await swipe(-100, 0);
      const moved = await seam(page);
      assert.ok(moved < 30, `sideways: ${moved}`);
      const top = await page.evaluate(() => scrollY);
      await swipe(0, -100);
      assert.ok((await page.evaluate(() => scrollY)) > top + 40, "the page scrolls");
      assert.ok(Math.abs((await seam(page)) - moved) < 3, "the seam stays");
    });
  });

  test("the headline fits a 320 px screen", async () => {
    await visit({ viewport: { width: 320, height: 700 } }, async (page) => {
      const right = await page.locator("h1").evaluate((h) => {
        const range = document.createRange();
        range.selectNodeContents(h);
        return Math.max(...[...range.getClientRects()].map((r) => r.right));
      });
      assert.ok(right <= 304, `the text ends at ${right}`);
    });
  });

  test("what changed keeps its outline in high contrast", async () => {
    await visit({ forcedColors: "active" }, async (page) => {
      const outlines = await page
        .locator("[data-outline]")
        .evaluateAll((all) => all.map((e) => getComputedStyle(e).borderStyle));
      assert.ok(outlines.length > 0 && outlines.every((o) => o === "solid"), outlines.join());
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
          await page.getByRole("button", { name: "Request changes" }).click();
          await check("compose");
          await page.getByRole("button", { name: "Send", exact: true }).click();
          await check("answer");
          await page.getByRole("button", { name: "Approve" }).waitFor();
          await check("second revision");
        });
      });
    }
  }
});
