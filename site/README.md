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

The site is meant to live at `https://twoup.sebasval.dev`, as a container. `Dockerfile` builds the page with Node and serves it with Caddy, as plain HTTP on port 80: HTTPS belongs to whatever is in front.

```sh
docker build -t twoup-site .
docker run --rm -p 8080:80 twoup-site   # http://localhost:8080
```

In Coolify:

| Setting | Value |
| --- | --- |
| Build pack | Dockerfile |
| Base directory | `/site` |
| Dockerfile | `/Dockerfile` |
| Port | `80` |

Any static host works too: run `npm ci && npm run build` with Node 22.23.4 or newer and publish `dist`.

Two optional variables, read when building, not when the container starts:

| Variable | In the container | What it does |
| --- | --- | --- |
| `SITE_URL` | `https://twoup.sebasval.dev`, or another with `--build-arg` | Adds the canonical address, the image for link previews and the sitemap. Without the container it has no default, so set it before going public. |
| `BASE_PATH` | Not used: it serves from the root | Only when the site lives in a subfolder, such as `/twoup/`. |

`Caddyfile` holds the cache rules, the security headers and the not-found page.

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
