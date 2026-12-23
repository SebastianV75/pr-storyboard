# A service with windows

Your agents, repositories, captures and GitHub login are on one computer. You may be at another. So Twoup is two parts: a **service** on the computer where the agents work, and **windows** that connect to it, from there or from a laptop.

**Where this is**: the service and what is said to it are in place. The window doesn't use them yet, neither on the same computer nor from another one. What this says about the window is what comes next.

```
 laptop                                       computer with the agents
┌──────────┐   ssh (your keys, your config)   ┌───────────────┐  socket  ┌───────────┐   gh   ┌────────┐
│  window  │ ───────────────────────────────▶ │ twoup connect │ ───────▶ │           │ ─────▶ │ GitHub │
└──────────┘        stdin and stdout          └───────────────┘          │  service  │        └────────┘
                                              ┌───────────────┐  socket  │           │  files ┌────────┐
                                              │    window     │ ───────▶ │           │ ◀────▶ │ inbox  │
                                              └───────────────┘          └───────────┘        └────────┘
                                                                          twoup add, reply ──────▲
```

## Who does what

| The service | The window |
| --- | --- |
| Reads the inbox folder and tells every window what is in it | Draws, and keeps what you are doing: the open PR, zoom, the theme |
| Writes answers (`decision.json`), postponements and what you have seen | Keeps the text you are writing, also without a connection |
| Reads GitHub through `gh`, once for all windows | Counts the ten seconds, and offers Undo |
| Sends decisions to GitHub, one at a time and once each | Says what came of each one |

**The countdown is in the window on purpose.** The service hears about a decision when the ten seconds are over, not before. If the laptop is closed or the network goes away in the meantime there is nothing on the other side that could go off, without needing a rule for it. The other way, a service that counts and is told to stop, would send exactly when the person can't be heard.

`twoup add`, `reply` and `guide` don't use the service. They read and write the folder as before, so they work with no window and no service, and agents notice nothing. The folder stays where it is and keeps its format: there is nothing to migrate.

## Getting there

**On the same computer**: a Unix socket at `service/socket` inside the inbox folder. `service` is readable only by its owner, which is what keeps other users out, and nothing listens on the network. It is not in `XDG_RUNTIME_DIR` because a session opened by SSH may not have the same one, and then there would be two services.

**From another one**: the window runs

```
ssh -T … -- <computer> <find twoup, and run "twoup connect">
```

and talks through its input and output. `twoup connect` starts the service if it isn't running and passes bytes along. OpenSSH does the hard part: who you are, the computer's key, your aliases and Tailscale names. There are no ports, accounts or passwords of ours.

- The name can only have letters, digits and `. _ - @ :`, and can't start with a dash. It is passed after `--`, without a shell.
- What runs there is a fixed text. Nothing the person types is in it.
- Host key checking is what your SSH configuration says. An unknown key is an error that tells you to run `ssh <computer>` once, never something Twoup accepts.
- `BatchMode` is on, since a window has no terminal to ask in. Forwarding of agents, ports and X11 is off.

Considered and left out: HTTP with a password on the tailnet (a port, a login and certificates to look after), forwarding the socket with `ssh -L` (needs a second command to start the service, and leaves files behind), and no service at all, with one process for each connection (two windows would read GitHub twice, and a connection that ends would take the sending with it).

## Starting and stopping

Opening Twoup is still one step. The window connects, and if nobody answers it starts `twoup serve` and tries again. A lock in `service/` makes sure there is only one. If no service can be started (a disk that doesn't take sockets, a path that is too long), the window does the work itself, as before.

The service ends by itself 30 seconds after the last window leaves, once nothing is being sent. There is nothing to enable at login and nothing left running. It has nothing to do without windows: GitHub is only read while somebody looks.

**After an update** the old service is still running. Whoever connects says its version; if it is newer, it asks the old one to end. That one takes nothing new, finishes what it is sending, and leaves. The new one starts. Other windows connect again by themselves. An older window never replaces a newer service.

## Protocol

Each side starts with a line of text, whose first three words will never change:

```
twoup 1 0.2.0 …
```

The protocol, the version of the app, and what else is needed. The window skips lines before it, because some shells print a greeting. **The protocol number must be the same; the version of the app doesn't have to be.** If it isn't, both know which side is older and the window says which one to update. A new kind of message that can be ignored doesn't change the number. Anything else does.

After that come frames: four bytes of length, one that says what it is, and the content, which is JSON or a piece of a capture. A frame that is longer than its limit ends the connection.

| From the window | At most 1 MB each |
| --- | --- |
| `Look` | How the window is being looked at, so GitHub is only read for someone |
| `Want` | The code, checks and comments of a PR |
| `Shot` | A capture |
| `Mark` | What a PR was like when it was seen, and until when it was put off |
| `Do` | An answer or a decision for GitHub, with an identifier |
| `Ask` | What came of these identifiers |
| `Heard` | The person was told |

| From the service | At most 32 MB each |
| --- | --- |
| `Inbox`, `Seen` | All the stories with their answers, whenever something changes |
| `List`, `Trouble`, `Open` | What GitHub says |
| `Fate` | What came of a decision |
| `Shot`, `NoShot` | A capture is coming, or it can't |

Nothing depends on having received an earlier message: after connecting again the service sends everything it knows, and the window compares.

## Never twice, never by surprise

1. The window makes an identifier for each decision and sends it when the ten seconds are over.
2. The service writes the identifier down **before** calling GitHub. One it already knows is not sent again: it answers with what came of it. If it can't be written down, it isn't sent, then or later.
3. If the connection is lost before there is an answer, the window says that it is checking, connects again and asks. It never sends the same `Do` again on its own. An identifier the service never saw is written down as not sent, so it can't arrive later either.
4. A window that connects again closes its earlier connection first, so nothing that was stuck on the way is taken afterwards.
5. If the service itself ends while sending, that decision becomes "Not confirmed". As today, the next try looks at GitHub before sending anything. It also waits for the `gh` that was left on its own, which keeps the lock of whoever sends.
6. What nobody was told, because the window was closed, is told to the next one, however long that takes.
7. If what was written down can't be read, it is put aside, and what isn't known is "Not confirmed", never "not sent".

An answer for the agent only writes a file, and writing it twice changes nothing. So it is done first and written down after.

| What happens | What the window says |
| --- | --- |
| The network goes away or the laptop is closed during the ten seconds | Nothing was sent. The PR is back, with the reason |
| It goes away right after | It is checking. Then sent, not sent, or not confirmed |
| It goes away while you write | Your text stays. You can go on writing, and send once it is connected |
| The service or the computer goes down while sending | Not confirmed, and it looks before trying again |

Both sides send something every three seconds over SSH, and give the connection up after twelve in silence. A window then connects again after 1, 2, 4, 8, 15 and then every 30 seconds, and at once when asked. A computer that wakes up from sleep doesn't take a message that waited for it.

## Several windows

Any number, from any computer. All see the same inbox, and an answer given in one shows in the others. The countdown is only in the window it was decided in. If two decide the same PR, the service takes them one after the other, and the second finds it done or changed. Two reviews that say different things are both sent, in that order, as on GitHub. An answer about an earlier revision than the one that is there is refused, so a window that is behind can't replace a newer one.

## Captures

On the same computer the window opens the files directly. From another one it asks for those of the PR on screen first, then for those of the next. They come in pieces of 64 KB, so an answer never waits behind a picture.

They are kept in `twoup/remote/<computer>` in the cache folder of the system, readable only by you, and removed when their PR leaves the inbox. The window makes the file names; no path from the other side is used. A capture can't be larger than 64 MB. Code and comments from GitHub stay in memory and are never written on the laptop. The login stays in `gh`: neither a token nor `gh` is needed on the laptop.

## What we looked at

- [Herdr](https://herdr.dev/docs/persistence-remote/): a server that goes on without its windows, SSH with your own configuration, and "a version difference alone does not replace or restart a running remote server".
- [Rex](https://flaviocopes.com/rex/): the app starts and manages its own server, over a Unix socket, and "does not have its own password or SSH-key login system".
- [OpenCode](https://opencode.ai/docs/server/): the interface is one more client of the server. It uses HTTP because browsers and editors connect too, which Twoup doesn't need.

Only ideas were taken from them, no code.
