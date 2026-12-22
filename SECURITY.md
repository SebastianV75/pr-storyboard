# Security

Please don't open a public issue for a vulnerability. [Report it privately](https://github.com/SebastianV75/twoup/security/advisories/new) instead, with the steps to reproduce it and the version or commit you used.

Fixes go into the latest release only.

Worth knowing when you look for problems: Twoup reads files that agents write to a local folder, and opens the addresses they pass to `--before` and `--after` in an installed browser with an empty profile. It merges and reviews pull requests with the login of GitHub CLI, only for a decision taken in the window.

It also replaces itself with newer releases of this repository, when somebody presses Install. The download comes over HTTPS and has to match its size, its published `.sha256` and, when GitHub shows one, its digest. All of them come from GitHub, so they catch a damaged download, not a malicious release from somebody who took over the repository or its workflow: releases are not signed yet.
