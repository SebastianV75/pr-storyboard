import preact from "@astrojs/preact";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "astro/config";

// Where the site will live. Both are optional: without SITE_URL the page builds, but leaves out
// the tags that need an absolute address (canonical, og:url, og:image).
const site = process.env.SITE_URL || undefined;
const base = process.env.BASE_PATH || "/";

export default defineConfig({
  site,
  base,
  output: "static",
  integrations: [preact()],
  vite: { plugins: [tailwindcss()] },
  build: { inlineStylesheets: "always" },
  devToolbar: { enabled: false },
});
