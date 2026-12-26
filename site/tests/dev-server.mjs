// Global setup of `node --test`: one development server for every test file, with the pages they
// visit compiled ahead of time. Astro's development server builds a page on its first visit, so
// three files starting their own server used to compile the same pages at once, while a test was
// already waiting for its page to open.
import { compile, serve } from "./browser.mjs";

const routes = ["", "components", "components/line", "components/sections"];
let server;

export async function globalSetup() {
  server = await serve("dev");
  process.env.TWOUP_DEV_URL = server.url;
  await compile(server.url, routes);
}

export async function globalTeardown() {
  server?.stop();
}
