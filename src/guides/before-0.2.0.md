## Show visual changes in Twoup

When a pull request changes what people see, or how fast something is, show it to the person. On the
branch of the pull request, after opening it:

1. twoup add --ask "THEIR REQUEST, IN THEIR WORDS" --before SOURCE --after SOURCE
   SOURCE is a page address, an HTML file or a PNG, with the same page and state both times. "Before"
   is always the base branch: another worktree, or git show main:FILE > before.html beside FILE. For a new
   page, leave it out. A page behind a login needs a PNG. What changed is outlined by itself.
   Numbers, only if you measured them: --metric "Page load,840,310,ms"
   If it prints a warning, fix that and run it again.
2. twoup reply --wait 600
   If your tool stops commands sooner, wait less and run it again while it says "waiting".
   "changes": make them, push, and run add with --after; it remembers the rest.
   "approved": it is still open; merging is up to the person. "merged": they merged it.
   "closed": it was closed without merging; stop there.

Without gh, add --repo OWNER/NAME --pr NUMBER --title TITLE. reply also works for a pull request
you sent nothing for; there, a request stays until Twoup reads your push, about a minute: do it once.
