import preact from "@astrojs/preact";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "astro/config";

// Where the site will live. Both are optional: without SITE_URL the page builds, but leaves out
// the tags that need an absolute address (canonical, og:url, og:image).
const site = process.env.SITE_URL || undefined;
const base = process.env.BASE_PATH || "/";

// Every component in all its states, at /components, and the line at work at
// /components/line. Only while developing: it is never built.
const reference = {
  name: "reference",
  hooks: {
    "astro:config:setup": ({ command, injectRoute }) => {
      if (command !== "dev") return;
      injectRoute({ pattern: "/components", entrypoint: "./src/reference/index.astro" });
      injectRoute({ pattern: "/components/line", entrypoint: "./src/reference/line.astro" });
    },
  },
};

export default defineConfig({
  site,
  base,
  output: "static",
  // `compat` lets components written for React, such as the ones from shadcn/ui and interior.dev, run
  // on Preact.
  integrations: [preact({ compat: true }), reference],
  vite: { plugins: [tailwindcss()] },
  build: { inlineStylesheets: "always" },
  devToolbar: { enabled: false },
});
