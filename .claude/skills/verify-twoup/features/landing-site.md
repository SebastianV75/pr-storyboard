# Website

One static page, Astro and Tailwind with Preact (`site/README.md`), for `twoup.sebasval.dev`.

## Drive it

`scripts/verify.sh site` installs the dependencies if they are missing or older than `package-lock.json`, then runs
`npm run build` (type check and `dist/`) and `npm test`. The tests open the built page, so after a
change build again before testing. They need Node 22.23.4 or newer and Chrome or Chromium (`CHROME`
names another), and they check behavior, accessibility and the design tokens.
Some tests in `tests/line.test.mjs` measure motion and can fail on a busy machine: run again once it
is idle, and report a failure that comes back.

To look at a change, serve the built page. `--ignore-lock` keeps the server in your process: without
it Astro sends it to the background when an agent runs it, and nothing stops it.

```bash
cd site
node node_modules/astro/bin/astro.mjs preview --port 4321 --ignore-lock
```

In the background, keep `cd` on its own line: with `cd site && node ... &`, `$!` is a subshell and
killing it leaves the server running. If the port is taken, another checkout may be serving it:
use another one, and stop only your own.

Check `http://localhost:4321` at desktop and phone widths, in dark and light, with screenshots saved
to the evidence folder, then stop the server. `dev` instead of `preview` also serves every component
at `/components`.

What the page says the app does must match *What works today* in the README.
