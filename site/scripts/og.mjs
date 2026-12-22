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
  // The headline over the comparison, without the copy between them. The comparison is as tall as
  // what is left, so all of it is in the picture.
  content: `header nav, header button, #hero > :not(:first-child, :last-child) { display: none !important }
    #hero [data-stage] { height: 379px !important }`,
});
await page.waitForTimeout(200);
await page.screenshot({ path: fileURLToPath(new URL("../public/og.png", import.meta.url)) });
await close();
