# Twoup website

One static page, built with Astro, Tailwind and shadcn/ui components on Preact. Only the demo and the copy buttons load JavaScript files, and the theme switch is a short script in the page; the rest is plain HTML.

```sh
npm ci
npm run dev      # http://localhost:4321, and every component at /components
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

`src/pages/index.astro` only puts the sections in order. Each section is one file with its own words, so two people can work on two of them without touching the same file:

| Part of the page | File |
| --- | --- |
| Header and navigation | `src/components/sections/header.astro` |
| Headline, main buttons and demo | `src/components/sections/hero.astro` |
| Works with any agent (`#agents`) | `src/components/sections/agents.astro` |
| Your GitHub pull requests (`#github`) | `src/components/sections/github.astro` |
| What works today (`#today`) | `src/components/sections/today.astro` |
| It stays on your machine | `src/components/sections/local.astro` |
| Install (`#install`) | `src/components/sections/install.astro` |
| Footer | `src/components/sections/footer.astro` |

What the page says it does should match [What works today](../README.md#what-works-today).

- `src/styles/tokens.css`: every color, size, space, radius, shadow, layer and curve, named by what it is for. It follows [docs/DESIGN.md](../docs/DESIGN.md). Components write no values of their own, and `tests/tokens.test.mjs` checks it.
- `src/components/ui/`: shadcn/ui, adjusted to the tokens. Add more with `npx shadcn@latest add <name>`, then move its sizes, colors and shadows to the tokens: the test lists what is left.
- `src/components/interior/`: from [interior.dev](https://www.interior.dev), MIT. Add more with `npx shadcn@latest add @interior/<name>`, then read the code and move it to the tokens. Leave Interior Pro out, it is paid.
- `src/components/twoup/`: what is Twoup's own, such as the seam, the headline, a block of commands or a section.
- `src/components/demo/`: the demo. `demo.tsx` holds what happens and `use-seam.ts` moves the seam. It only shows what the app does today: the outlines are the ones `twoup add` finds in those captures, and the commands and their output are the real ones. The agent is scripted, and the page says so. The words and coordinates are in `src/lib/sample.ts`, and `capture.tsx` draws the captures.
- `src/reference/`: the page with every token and every component in all its states, at `/components` in `npm run dev`. It is never built. A new component goes there too.
- `src/layouts/page.astro`: the metadata, and the theme before anything is painted.
- `src/assets/fonts/`: the app's Inter, cut down to the characters the page uses, and IBM's own Latin file of Plex Mono, whose license reserves the name for unmodified files. Other characters fall back to a system font.
- `src/assets/shots/`: the app's own window with the demo's pull request, taken from a debug build. Its GitHub list is sample data. The outlines are the ones the app found.
- `public/og.png`: made from the page with `npm run og`, after a build.

## Preact, not React

`preact/compat` runs components written for React, so the ones from shadcn/ui, Radix and interior.dev work without changes. What a visitor downloads as JavaScript, compressed, measured in December 2026:

| | JavaScript |
| --- | --- |
| Before the copy button | 25.9 kB |
| Preact, with the copy button moved by CSS (this site) | 28.6 kB |
| Preact, with the copy button as interior.dev ships it, on Motion | 69.7 kB |
| React, with the same | 127.8 kB |

Most interior.dev components bring Motion with them, 41 kB here. Move simple things with CSS, as `copy-button.tsx` does, and add Motion only for what needs springs or gestures.
