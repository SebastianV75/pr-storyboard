// Draws public/og.png from the built page, so the preview always matches the site.
// npm run build && npm run og && npm run build
import { fileURLToPath } from "node:url";
import { open } from "../tests/browser.mjs";

const { page, close } = await open({
  viewport: { width: 1200, height: 630 },
  colorScheme: "dark",
  reducedMotion: "reduce",
});
await page.addStyleTag({
  content: `header nav, header button, [data-hero] a, [data-hero] > div > div:not(:first-child) { display: none !important }
    [data-hero] .noscript\\:hidden { display: none !important }`,
});
await page.waitForTimeout(200);
await page.screenshot({ path: fileURLToPath(new URL("../public/og.png", import.meta.url)) });
await close();
