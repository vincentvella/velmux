# Changelog

What changed in each release of velmux. Each version links to its release
(downloads and checksums), and `velmux update` gets you the newest.

## [Unreleased]

## [0.27.1] - 2026-12-31

### Fixed

- The cursor no longer flashes through the sidebar's PR numbers and marks while
  velmux redraws.

## [0.27.0] - 2026-12-28

### Added

- `velmux remove-repo <repo>` takes a repo out of velmux from the command line,
  by name or path, as **remove repo** in its menu does. It works when the repo
  has been moved or deleted, which used to leave it listed until a restart.
- `make_slots`, in the global config or a repo's `.velmux.toml`: `"as-needed"`
  (the new default) makes a slot only when a claim finds none free, up to
  `slots`, so a repo you work on one task at a time keeps one; `"up-front"`
  makes them all at the first claim, as before.
- `velmux gc` removes free slots above `slots`, so lowering it gives the space
  back (never a slot in use, or a free one with changes in it).
- The configuration docs say what a release keeps, and how to keep a slot's
  secrets (`keep` or `link`).

## [0.26.1] - 2026-12-12

### Fixed

- A workstream whose PRs all pass showed `1 PR ✓`, and with its Claude
  finished, `1 PR ✓ ✓`. The check joins the count now (`1 PR✓`), so a `✓` on
  its own is only ever a finished Claude.
- Checks still running showed as `…` (`#142…`, `…1` on a workstream), which
  read as cut-off text; they're `▸` now (`#142▸`, `3 PR ✗1 ▸1`).

## [0.26.0] - 2026-12-11

### Changed

- Releasing a workstream closes its panes (its Claude, any shells) instead of
  moving them to a repo's checkout: its conversation is kept with it, and
  resuming the workstream brings it back. The confirmation says so.

## [0.25.2] - 2026-12-08

### Fixed

- **update** on a Homebrew or cargo install opened its command in a pane
  where you were working (in a workstream, in its one tab, over its Claude).
  It runs in the background now, like the other jobs, and velmux restarts
  into the new version on its own; a failure says so, with the command's
  output in `update.log` in velmux's state folder.

## [0.25.1] - 2026-12-08

### Fixed

- `⏏ free` on a merged slot in a workstream holding several offered to
  release the whole workstream; it frees that slot (the workstream's only
  slot still releases the workstream).

## [0.25.0] - 2026-12-08

### Added

- `velmux workstream "<name>" --remove` (or inside one, without the name)
  removes an empty workstream. One still holding slots, or with panes open
  (its Claude), is refused with what to do first.

## [0.24.0] - 2026-12-08

### Changed

- A workstream stays a workstream, with or without slots: releasing its last
  slot no longer turns it into a scratch session. Scratch sessions are their
  own kind, promoted to a workstream for good when their Claude claims a slot
  or from their menu (**make it a workstream…**).
- A slot released from a workstream on its own parks its branch with that
  workstream (`▫ feat/x` under it), to resume back into it or discard, instead
  of as a separate parked workstream. A parked workstream left that way by
  0.23.0 joins its open workstream of the same name.

### Added

- `velmux workstream --rename "<new name>"` renames the workstream you're in
  (or `velmux workstream "<name>" --rename …`, any one); the velmux skill tells
  a workstream's Claude to name its workstream in plain English with it.
- The sidebar scrolls with the wheel when it's longer than the screen (it
  only followed the place you were in, so its end could be out of reach).
- The sidebar's repos are now the **Pool**: a line each, with its free slots
  out of all of them (`3/5 free`, its colour sliding from green through
  yellow to red by the fraction free: 2/4 and 4/8 match; `no slots` for a
  repo without a pool) and its checkout's agents and changes. Clicking one
  opens it in place (its checkout and claimed slots, each with its
  workstream) and shows its page in the pane area: every slot with its
  branch, how it stands, its PR and its workstream.
- A workstream's slots and parked branches hang under it as a tree (`├ ▪`,
  `└ ▫`), so what belongs to which is clear. Sidebar glyphs: filled is live and
  hollow parked, a diamond a workstream (`◆` / `◇`) and a square a slot
  (`▪` / `▫`); a checkout is `⌂`; a workstream's name is bold.

### Fixed

- Moving a workstream's only slot into another removed it, but left you on
  it: a blank place, and its repo no longer refreshed often.

## [0.23.0] - 2026-12-08

### Changed

- **Workstreams are how you work.** Every piece of work is a workstream: one
  Claude, one tab, and slots from any repos. A Claude claiming a slot from a
  repo's checkout makes a workstream and moves into it as its Claude; a slot
  you claim yourself gets one too, with its Claude started; a slot claimed
  outside velmux is wrapped in one. The sidebar lists workstreams (slots only
  show under theirs) and each repo as its checkout.
- Workstreams have English names: the claiming Claude's title for its
  conversation, else one made from the branch (`feat/saved-cards` is "Saved
  cards"). A scratch session takes one when it claims its first slot, and
  renaming a workstream renames it everywhere (`velmux workstream` finds the
  one you're in by its folder).
- A workstream has one tab: shells and editors open as splits in it, and
  **shell here** on a slot opens one working in that slot, with its `$PORT`.
  Checkouts keep their tabs.
- Scratch sessions are workstreams with no slots, listed under Scratch: their
  Claude is told to claim a slot (`velmux claim <branch> --repo <repo>`) before
  changing a repo's code, and once it does the session moves up among the
  workstreams.
- Parked work comes back as a parked workstream; **discard its parked
  changes…** replaces "forget it". A slot's menu has **move to workstream…**
  (and **move to its own workstream** when its workstream holds several).
- `velmux release` from a workstream's Claude releases the workstream when it
  holds one slot, else the slot the pane is working in. In a workstream,
  `velmux claim` without `--repo` uses the repo it's working in (or its only
  one), and `<prefix> 0` goes to that repo's checkout.
- A workstream has one Claude: it starts when the workstream is made, and
  asking for another there (or in one of its slots) shows that one. A slot
  joining with a Claude of its own has that conversation parked, back when the
  slot leaves.
- Workstream folders live in `.pools/.persistent/ws-<id>/` (a random id, so a
  later workstream of the same name doesn't pick up the old conversation),
  with a `CLAUDE.md` that names the slots and imports each repo's own. A
  released workstream keeps its folder while it's parked, and resuming it
  resumes its Claude there. Existing workstreams keep their folders.

### Fixed

- Text cut off in a pane that narrowed (a split opened, the window shrank)
  stayed cut off when it widened again, leaving ragged narrow columns of
  output. Panes now re-wrap their lines and scrollback on resize, as a
  terminal does, and saved history keeps wrapped lines whole so it re-wraps
  when restored.
- On Windows, `velmux move <path>` into a slot landed in the repo's checkout
  instead: the path kept Windows' `\\?\` prefix and matched no slot.

## [0.22.1] - 2026-11-07

### Fixed

- `velmux gc` set up a whole pool for a repo that had none (and grew one to
  its configured size, installing in every slot). It now only recreates slots
  whose folders are gone.

## [0.22.0] - 2026-11-07

### Added

- `velmux gc --merged`, and **clean up merged branches…** in a repo's menu:
  parked branches whose PR merged after they were released (or whose changes
  the base already has, as after a squash merge) are forgotten and deleted.
  Parked uncommitted changes are kept.

## [0.21.0] - 2026-11-07

### Added

- `velmux claim --rehome`: a pane claiming a slot in another repo moves there
  for good, so a release leaves it at that repo's checkout instead of taking
  it back to the repo it started in.

### Fixed

- An agent that outlived an update of itself (Claude Code deletes the version
  still running) stopped being recognised: its pane lost its state (no working
  dot) and showed one of its helpers (an MCP server's `node`) instead.

## [0.20.0] - 2026-11-04

### Added

- **add a slot** in a repo's menu, and `velmux add-slot`: one more slot for
  the repo (installed like the rest), kept from then on. A claim that finds
  every slot in use points to it.

### Changed

- A checkout's uncommitted changes (`✎2`) show beside its name, muted like a
  slot's `*`, instead of in bold yellow among the agents' marks on the right,
  where it looked like one more agent state.

### Fixed

- Windows: an agent showed PowerShell's window title (`Administrator:
  C:\…\pwsh.EXE`) as its task, crowding out what it's doing.

## [0.19.2] - 2026-11-02

### Fixed

- No change to velmux itself. An end-to-end test that sometimes failed on
  Linux CI (it clicked a sidebar row before a redraw moved it) now waits for
  the redraw, so releases are not held up by it.

## [0.19.1] - 2026-11-02

### Fixed

- A claim in a repo that was renamed while velmux had it open, with a symlink
  left at the old path, goes to the repo where it is now. It used to build a
  second, empty pool of fresh worktrees at the old path, reached through the
  symlink. A repo that's gone altogether is refused instead of rebuilt.

## [0.19.0] - 2026-11-01

### Added

- Move a conversation anywhere while it runs, without releasing or claiming:
  "move to…" in the pane menu or `<prefix> M` opens the location picker, and
  `velmux move <where>` takes a repo, `repo/slot-2`, a path, or a branch a slot
  has. See [CLI](docs/cli.md).

### Fixed

- `velmux release` sends a pane back where it came from. A pane that claimed a
  slot in another repo (`--repo`) used to land in that repo's base afterwards,
  listed under a repo it had nothing to do with.
- `velmux claim <branch>` for a branch a slot already has moves the pane into
  that slot. It used to take a fresh slot and fail there, because git refuses a
  second checkout of a branch.

## [0.18.0] - 2026-10-28

### Added

- Any program can show in the sidebar and the agents view like an agent by
  reporting its state (OSC 7501 `state=working|blocked|idle|done|error`, as
  Codex and herdr do), with its window title beside it: a CI watcher, a long
  build. `error` needs you. See [Agents](docs/agents.md#any-program-can-say-what-its-doing).

## [0.17.0] - 2026-10-27

### Added

- `velmux panes [--json]`: every pane, where it is (repo, slot and branch, or
  workstream) and what's running in it, with yours marked; and
  `velmux close-pane <n>`. A claim moves the pane it runs in, and this is how a
  script or agent can see where it went. The Claude skill points agents at it.

### Fixed

- The first claim in a repo with no slots yet set every slot up and installed
  dependencies in all of them before claiming, with every slot still showing
  free; it now creates them, takes one at once and installs only that one
  (the rest install when they're claimed; `velmux init` still warms them all).
- A second `velmux claim` from a pane whose first was still running (a slow
  install looks like a dead claim) was taken too, and moved the pane twice;
  it's now refused until the first is done.
- Windows: a pane whose program exited (or was closed) could stay open, as
  the console keeps its output open until the pane goes; velmux now notices
  the exit itself.

## [0.16.1] - 2026-10-26

### Changed

- A failed dependency install no longer fails the claim: the slot is yours
  anyway, it shows `✗ install` (and `velmux status --json` has the error), and
  the next claim tries again.

### Fixed

- `velmux claim --no-install` and `--no-fetch` from inside a velmux pane were
  ignored: the server always fetched and installed.

## [0.16.0] - 2026-10-26

### Added

- Windows (10 1803 and later, 11). Panes run PowerShell over ConPTY, clients
  and the server talk over the same Unix socket (which Windows has too), and
  agents are found in a pane's process tree. Repo hooks run in Git for
  Windows' `sh`, so a `.velmux.toml` works the same everywhere. `velmux
  restart` starts panes again there (agents resume their conversations), since
  Windows can't hand a pane to a new process. Install it with
  `irm https://velmux.com/install.ps1 | iex`; see
  [Getting started](docs/getting-started.md#windows).
- npm installs of Claude Code (`node …/@anthropic-ai/claude-code/…`) are
  recognised as Claude.

### Fixed

- Line endings are pinned to LF (`.gitattributes`): a checkout with
  `core.autocrlf` (Git for Windows' default) embedded the skill and agent
  plugins with CRLF.
- A new conversation in a workstream with no repos in it yet took up to 30
  seconds to be named after it.

## [0.15.1] - 2026-10-26

### Fixed

- Copying a command an agent wrapped no longer glues words together when a
  line ended in a long path or URL: the space goes back unless the two pieces
  are too long to fit on one line (a word split at the edge).

## [0.15.0] - 2026-10-23

### Added

- The agents view shows how full each Claude conversation's context is
  (`claude · 84k context`), from its transcript.

### Changed

- Lighter in the background: slots are checked every 2s only in the repo
  you're in (or your workstream's repos) and repos with an agent working; the
  rest every 30s. In big repos (a few hundred ms of `git status` per slot) this
  was close to a CPU core, all the time.

## [0.14.0] - 2026-10-23

### Added

- Parked work older than 30 days is flagged (its age in the warning colour),
  and the repo's menu can discard it all at once (**discard parked work older
  than 30 days…**; commits stay on the branches). `velmux gc
  --parked-older-than <days>` does it from the command line.
- The agents view puts the agents that need you under **Needs you**, groups
  the rest under their workstream or repo, and says how long each has been in
  its state (`blocked 4m`, `working 12m`).

## [0.13.0] - 2026-10-23

### Added

- A workstream released with unfinished work is kept as one
  (`◌ checkout · 2 branches`), and **resume workstream** brings it all back:
  its branches claimed back into it with their work and conversations, and its
  own conversation too.
- A workstream's menu: **sync all slots** (every slot behind its base) and
  **push & open PRs** (every slot without a PR), one step for all its repos.
- `velmux workstream [name] [--json]`: a workstream's slots (repo, branch,
  path, state) from the command line; inside one, the one you're in. The skill
  tells agents about it.
- `<prefix> space` opens the menu for what's focused, from the keyboard: the
  focused pane's (whose last item opens its slot's, repo's or workstream's), or
  the place's when there's no pane.

## [0.12.0] - 2026-10-23

### Added

- A workstream whose PRs have all merged says so (a notification) and shows
  **⏏ release** on its row; a click releases it.

## [0.11.0] - 2026-10-22

### Added

- velmux keeps what it installed up to date: after an update, the Claude skill
  is refreshed if it's still as velmux wrote it (one you've changed, or one
  from before velmux kept track, is only flagged, once per version, and in
  `velmux doctor`), and so are its instructions in Codex's, Gemini's and
  opencode's files.
- **conversation to the right** and **agent to the right…** in a pane's menu:
  a new conversation split beside the pane, right where it is.
- Claude conversations in a workstream are named after it, and ones in a
  repo's checkout `<repo> · <Claude's own title>`, as slots' already are after
  their branch.

## [0.10.0] - 2026-10-22

### Added

- A workstream's row sums up its slots' pull requests (`3 PR ✗1 …1 ⇡1`, or `✓`
  when all pass), and its menu has **open all PRs**.

### Changed

- The README and velmux.com describe workstreams and the agents velmux knows.
- Inside: the server is split into modules (mouse, menus, slots, PRs,
  conversations), with a map in CONTRIBUTING; nothing behaves differently.

## [0.9.2] - 2026-10-22

### Fixed

- Dragging a selection down to the bottom of a pane scrolls (a pane at the foot
  of the screen has no row below it to drag onto), and holding it at the top or
  bottom edge keeps scrolling.

## [0.9.1] - 2026-10-22

### Fixed

- The pane menu in an agent's pane: Claude Code turns the mouse on, so its
  right-clicks were going to it; an agent's pane now always gives the menu.

## [0.9.0] - 2026-10-22

### Added

- A pane's right-click menu: split right, split down, zoom / unzoom, copy mode,
  close pane. In an app that takes the mouse itself (vim), its title bar
  gives the menu.

## [0.8.0] - 2026-10-22

### Added

- Working / blocked / idle for GitHub Copilot CLI, Cursor Agent, Droid, Devin
  CLI, Qwen Code, Grok CLI, Qoder CLI, Kimi Code, Letta Code, Antigravity CLI,
  Kilo Code, pi, oh-my-pi and Hermes Agent, from herdr's detection rules
  (their permission prompts, spinners, titles and progress reports), instead of
  just "working while output flows". They show as blocked when they ask you.

### Fixed

- Copying from an agent's pane also rejoins lines it wrapped at a space
  (Claude's paragraphs, and commands it broke before a flag), putting the
  space back; list items, boxes and code keep their line breaks.

### Changed

- Releasing a workstream keeps its own conversation: its panes move to its
  first repo's checkout, still running, instead of closing. Its folder goes
  once nothing is working in it.

## [0.7.1] - 2026-10-22

### Added

- **claim a slot in a repo…** in a workstream (its right-click menu, or `n` on
  its empty screen): pick a repo and a branch, and the slot joins it.

### Changed

- Releasing a slot (its menu, `⏏ free`) or a whole workstream moves the panes
  open in it back to the repo's checkout, still running, instead of closing
  them.
- The demo screenshots show a workstream.

## [0.7.0] - 2026-10-21

### Added

- **Workstreams**: slots from one or more repos grouped as one piece of work,
  in their own section of the sidebar, with a place where one agent reaches
  every slot (its folder links to each, one subfolder per repo). Start one from
  the heading's `+` or a slot's **add to workstream…**, drag slots in and out,
  and let an agent bring in another repo with
  `velmux claim <branch> --repo <repo>`. **release workstream…** hands back all
  of its slots.

### Changed

- The sidebar has three sections: Workstreams, Repos and Scratch (the scratch
  sessions' divider is now a heading).
- A menu opened from another menu (the agent and workstream pickers) appears
  where that one was.

## [0.6.0] - 2026-10-21

### Added

- A slot's Claude conversations are named after it: its branch, or the name
  you gave the slot, as a `/rename` title, so the `/resume` picker and
  conversation search show it. One you've named yourself keeps your name;
  `name_conversations = false` turns it off.
- A slot whose PR has merged shows `#142⇡ · ⏏ free`: click **⏏ free** to
  release it.

### Changed

- New conversations in a repo always start in its checkout, even from a slot:
  they plan there and claim a slot of their own. Claiming a slot by hand opens a
  shell in it.
- Next / previous place (`⌘⌃]` / `⌘⌃[`, `<prefix> .` / `,`) visit every place
  in the sidebar, in its order, instead of skipping ones with no panes open.

### Fixed

- Copying from an agent's pane rejoins the long lines (commands, paths) the
  agent wrapped itself, instead of copying its line breaks and indentation.
- Installs and claim hooks run in your shell, so nvm (and fnm, mise…) pick the
  slot's node version; with a `.nvmrc`, nvm is switched explicitly.
- `suspended (tty input)` when a claim ran an install: nothing velmux starts
  can take over your terminal any more.
- After an agent exits, its pane becomes your own shell, always interactive
  (your `.zshrc` loads).
- The pool's file lock no longer fails a claim where it can't be taken
  (sandboxes, filesystems without `flock`).

## [0.5.0] - 2026-10-21

### Added

- A resizable sidebar: drag its edge, or `<prefix> <` / `>`. Its width is kept
  across restarts, never narrower than 20 columns.
- Resize keys repeat without the prefix, like tmux: `<prefix> > > >`, and
  `<prefix> H H H` for splits.
- A slot's PR number opens the PR when clicked (it's a terminal hyperlink too);
  `$BROWSER` is used when set.

### Changed

- Slots take two lines in the sidebar: the branch gets the whole first line
  (with its dirty mark and agents' states); the second has the slot (`@2`), how
  it stands against the base (`↓3 ↑1`), its PR and checks, and any conflict.

## [0.4.0] - 2026-10-21

### Added

- Codex, Gemini CLI and opencode are followed like Claude Code: working /
  blocked / idle, conversations resumed after a restart, Codex and Gemini
  conversations in search, velmux's instructions in the checkout. **New
  conversation with…** starts any agent that's installed.
- 15 more agents are resumed after a restart through a session hook or plugin
  that `velmux skill install` adds: GitHub Copilot CLI, Cursor Agent, Droid,
  Devin CLI, Qwen Code, Grok CLI, Qoder CLI, Kimi Code, Letta Code, Mastra Code,
  Antigravity CLI, Kilo Code, pi, oh-my-pi and Hermes Agent. `velmux doctor`
  lists any not hooked yet.
- Pools laid out beside the repo (`shop-pool-1`, `shop-pool-2`…, the way some
  other tools do it) are taken in as its slots where they are.
- `focus_follows_mouse = true`: focus follows the pointer between panes.

### Changed

- Sharper working / blocked detection for Codex, Gemini CLI and opencode
  (rules adapted from herdr): Codex's trust and update dialogs, questions and
  approvals; Gemini's confirmations; opencode's permission picker and progress
  bar.

## [0.3.0] - 2026-10-21

### Added

- Update checks: velmux asks velmux.com at startup and twice a day and says
  once per release when a newer one is out (`↑` on the menu). **update
  velmux…** / `velmux update` updates it the way it was installed (Homebrew, a
  checksum-verified swap of a downloaded binary, cargo); `update_check = false`
  turns the checks off.
- velmux.com, with the docs, an install box for your platform and
  `curl -fsSL https://velmux.com/install.sh | sh`.

## [0.2.0] - 2026-10-21

### Added

- First run: a welcome screen, and empty places that show their single-key
  actions and a get-set-up checklist (install the Claude skill, Ghostty keys,
  doctor). `velmux doctor` checks your setup.
- Sounds when an agent finishes or needs you (picked from a list, played as you
  browse), and notifications whenever your terminal isn't in front.
- The checkout stays current and clean: it's fast-forwarded to its upstream
  after each fetch, you're told which slots fell behind (**sync all slots**),
  uncommitted changes are flagged (`✎N`) with **move changes to a slot…**, and
  Claudes velmux starts can't edit it (a hook plus a permission rule;
  `guard = false`).

## [0.1.0] - 2026-10-21

The first release.

- A small pool of warm git worktree slots per repo, claimed for a task and
  handed back when it's done, with dependencies and build caches kept.
- Agents plan in a repo's checkout and claim a slot when they're ready to change
  code (the `velmux` Claude skill); unfinished work is parked and resumed with
  its conversation.
- A sidebar of every repo, slot and session with each agent's state, and a
  notification when one needs you.
- Tabs, splits, copy mode, mouse, themes, ⌘ shortcuts, conversation search, PR
  and CI status per slot, per-slot ports, and live restarts that keep every
  pane running.

[Unreleased]: https://github.com/vincentvella/velmux/compare/v0.27.1...HEAD
[0.27.1]: https://github.com/vincentvella/velmux/releases/tag/v0.27.1
[0.27.0]: https://github.com/vincentvella/velmux/releases/tag/v0.27.0
[0.26.1]: https://github.com/vincentvella/velmux/releases/tag/v0.26.1
[0.26.0]: https://github.com/vincentvella/velmux/releases/tag/v0.26.0
[0.25.2]: https://github.com/vincentvella/velmux/releases/tag/v0.25.2
[0.25.1]: https://github.com/vincentvella/velmux/releases/tag/v0.25.1
[0.25.0]: https://github.com/vincentvella/velmux/releases/tag/v0.25.0
[0.24.0]: https://github.com/vincentvella/velmux/releases/tag/v0.24.0
[0.23.0]: https://github.com/vincentvella/velmux/releases/tag/v0.23.0
[0.22.1]: https://github.com/vincentvella/velmux/releases/tag/v0.22.1
[0.22.0]: https://github.com/vincentvella/velmux/releases/tag/v0.22.0
[0.21.0]: https://github.com/vincentvella/velmux/releases/tag/v0.21.0
[0.20.0]: https://github.com/vincentvella/velmux/releases/tag/v0.20.0
[0.19.2]: https://github.com/vincentvella/velmux/releases/tag/v0.19.2
[0.19.1]: https://github.com/vincentvella/velmux/releases/tag/v0.19.1
[0.19.0]: https://github.com/vincentvella/velmux/releases/tag/v0.19.0
[0.18.0]: https://github.com/vincentvella/velmux/releases/tag/v0.18.0
[0.17.0]: https://github.com/vincentvella/velmux/releases/tag/v0.17.0
[0.16.1]: https://github.com/vincentvella/velmux/releases/tag/v0.16.1
[0.16.0]: https://github.com/vincentvella/velmux/releases/tag/v0.16.0
[0.15.1]: https://github.com/vincentvella/velmux/releases/tag/v0.15.1
[0.15.0]: https://github.com/vincentvella/velmux/releases/tag/v0.15.0
[0.14.0]: https://github.com/vincentvella/velmux/releases/tag/v0.14.0
[0.13.0]: https://github.com/vincentvella/velmux/releases/tag/v0.13.0
[0.12.0]: https://github.com/vincentvella/velmux/releases/tag/v0.12.0
[0.11.0]: https://github.com/vincentvella/velmux/releases/tag/v0.11.0
[0.10.0]: https://github.com/vincentvella/velmux/releases/tag/v0.10.0
[0.9.2]: https://github.com/vincentvella/velmux/releases/tag/v0.9.2
[0.9.1]: https://github.com/vincentvella/velmux/releases/tag/v0.9.1
[0.9.0]: https://github.com/vincentvella/velmux/releases/tag/v0.9.0
[0.8.0]: https://github.com/vincentvella/velmux/releases/tag/v0.8.0
[0.7.1]: https://github.com/vincentvella/velmux/releases/tag/v0.7.1
[0.7.0]: https://github.com/vincentvella/velmux/releases/tag/v0.7.0
[0.6.0]: https://github.com/vincentvella/velmux/releases/tag/v0.6.0
[0.5.0]: https://github.com/vincentvella/velmux/releases/tag/v0.5.0
[0.4.0]: https://github.com/vincentvella/velmux/releases/tag/v0.4.0
[0.3.0]: https://github.com/vincentvella/velmux/releases/tag/v0.3.0
[0.2.0]: https://github.com/vincentvella/velmux/releases/tag/v0.2.0
[0.1.0]: https://github.com/vincentvella/velmux/releases/tag/v0.1.0
