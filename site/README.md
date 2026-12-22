# Twoup website

One static page, built with Astro, Tailwind and shadcn/ui components on Preact. The demo is the only part that loads a framework.

```sh
npm ci
npm run dev      # http://localhost:4321
npm run build    # checks types and writes dist/
npm test         # demo and accessibility, on dist/; needs Chrome or Chromium
```

`CHROME=/path/to/browser` tells the tests which browser to use.

## Deploy

Not deployed yet. Any static host works:

| Setting | Value |
| --- | --- |
| Root directory | `site` |
| Node | 22.23.4 or newer |
| Build command | `npm ci && npm run build` |
| Folder to publish | `dist` |

Two optional variables, read when building:

| Variable | Example | What it does |
| --- | --- | --- |
| `SITE_URL` | `https://example.com` | Adds the canonical address and the image for link previews. Set it before going public. |
| `BASE_PATH` | `/twoup/` | Only when the site lives in a subfolder. |

`dist/404.html` is the not-found page. Files in `dist/_astro/` never change under the same name, so they can be cached forever.

## When a release is out

In `src/config.ts`, change `release` from `null` to `{ version: "0.1.0" }`. The main button then leads to the downloads in the install section, which are the files that `scripts/package.sh` builds. Check both links before deploying.

## Where things are

- `src/pages/index.astro`: the page and its words. What it says works should match [What works today](../README.md#what-works-today).
- `src/components/demo.tsx`: the demo. It only shows what the app does today: the outlines are the ones `twoup add` finds in those captures, and the commands and their output are the real ones. The agent is scripted, and the page says so. The words and coordinates are in `src/lib/sample.ts`, and `capture.tsx` draws the captures.
- `src/styles/global.css`: the colors in [docs/DESIGN.md](../docs/DESIGN.md).
- `src/assets/fonts/`: the app's Inter, cut down to the characters the page uses, and IBM's own Latin file of Plex Mono, whose license reserves the name for unmodified files. Other characters fall back to a system font.
- `src/assets/shots/`: the app's own window with the demo's pull request, taken from a debug build. Its GitHub list is sample data. The outlines are the ones the app found.
- `public/og.png`: made from the page with `npm run og`, after a build.
