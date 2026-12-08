# Working in slots

Each repo has a pool of **slots**: git worktrees at
`<pool_root>/<repo>/slot-N` (by default next to your repos, in `.pools/`). A slot
is either free or claimed for a branch. Claiming one is fast because its
dependencies and build caches are still there from last time.

How many: `slots` in the [config](configuration.md) (5 by default). Need one
more? **add a slot** in the repo's right-click menu, or `velmux add-slot`; it's
kept from then on.

Already have a pool laid out beside the repo, the way some other tools do it
(`~/Workspace/shop-pool-1`, `shop-pool-2`…, or `shop-slot-N`)? velmux uses those
worktrees as the repo's slots, where they are: one that's detached and clean is
free, one on a branch is in use, and nothing in them is touched. Slots it adds
later go beside them, as `shop-pool-N`.

![a slot's right-click menu](screenshots/slot-menu.svg)

Claude conversations in a slot are named after it, the way `/rename` would:
its branch, or the name you gave the slot (**rename**, `<prefix> W`). One in a
workstream is named after the workstream, and one in a repo's checkout
`<repo> · <Claude's own title>` (just the repo until Claude has titled it). That's
what the `/resume` picker and velmux's conversation search show, and a resumed
Claude shows it in its prompt box. One you've named yourself keeps your name.
Turn it off with `name_conversations = false`.

## Your checkout

The repo's own checkout is where agents read and plan; slots are where changes
happen. velmux keeps it that way:

- **It stays current.** After each background fetch, the checkout is
  fast-forwarded to its upstream (your main branch), never merged or rebased.
  If local changes are in the way, or it has commits of its own, it's left as it
  is and you're told. When main moves you're also told which slots are now
  behind; the repo's right-click menu has **sync all slots**. Turn it off with
  `fast_forward = false`.
- **Changes there are flagged.** Its row shows `✎2` when it has uncommitted
  changes. **Move changes to a slot…** (its right-click menu) stashes them,
  claims a slot on a branch you name, and puts them back there.
- **Claudes velmux starts can't edit it.** They run with two guards, passed
  with `--settings` and merged with your own settings: a Claude Code hook that
  refuses file edits inside the checkout and tells Claude to `velmux claim` a
  slot and edit there, and a permission rule denying those edits, which Claude
  enforces even where hooks are turned off. If your organisation's Claude
  settings switch both off (`allowManagedHooksOnly` / `disableAllHooks` and
  `allowManagedPermissionRulesOnly`), `velmux doctor` says so; agents are still
  asked to work in slots, and `✎` still flags changes. Turn the guards off with
  `guard = false`. (A Claude you start yourself gets the same advice from the
  [skill](getting-started.md#teach-claude-about-velmux), but no guards.)

## Claiming and releasing

**Claim** a slot for a branch: an existing local or remote branch is checked
out, a new one is created from the base ref (your main branch).

- Claude does it itself: `velmux claim feat/short-name` (with the
  [skill](getting-started.md#teach-claude-about-velmux) installed, or from the
  system prompt Claudes started in the repo get). Inside velmux its pane moves
  under the slot.
- You: `<prefix> n`, `⌘⇧N`, or the repo's right-click menu.
- Anywhere: `cd "$(velmux claim feat/login)"`.

The least recently used free slot is taken, fetched, switched to the branch, and
its dependencies installed if the lockfile changed. Configured `post_claim`
hooks run, and gitignored files like `.env` are linked from your checkout.

If the install fails, the slot is yours anyway: velmux warns, the slot shows
`✗ install` (`velmux status --json` has the error), and the next claim tries
again. `velmux claim --no-install` skips it.

**Release** hands it back: `velmux release` (Claude, or you in the slot),
`<prefix> r`, or the slot's right-click menu. Uncommitted work is stashed, the
slot is reset to the base ref, and everything that isn't dependencies or caches
is cleaned away. A Claude that claimed the slot moves back to your checkout,
still in the same conversation.

## Parked work

Releasing a branch that still has work on it (uncommitted changes, or commits
not on the base) **parks** it. A parked branch shows under the workstream it
was released from:

```
◆ Promo
└ ▫ feat/promo-banner   2 files · 3h
```

Click one to **resume** it: a free slot is claimed on that branch, the stashed
changes come back, and so does the Claude that was working on it: the
conversation itself if it's still open, else resumed from its transcript.
Claiming the branch by name does the same. **Discard** drops its stashed changes
(the branch and its commits are kept). From the command line: `velmux parked`,
`velmux discard <branch>`.

Parked work older than 30 days shows its age in the warning colour; the repo's
right-click menu then has **discard parked work older than 30 days…** to clear
it all out at once (the branches and their commits stay), and
`velmux gc --parked-older-than <days>` does the same from the command line.

A branch released before its PR merged stays parked after it merges (a squash
merge leaves its own commits off the base). Once velmux sees the PR merged, the
repo's menu has **clean up merged branches…**: it forgets them and deletes the
branches. `velmux gc --merged` does it from the command line, catching squash
merges git can see even without `gh`. Parked uncommitted changes are never
thrown away this way.

Commits made on a detached slot are kept on a `velmux/rescue/*` branch and parked
like any other.

## Slot health

Slot rows show:

| | |
|---|---|
| `↓3` | the base has 3 commits the slot doesn't |
| `!` | a rebase or merge stopped on conflicts |
| `⋯` | still being set up (the step shows in the status line) |

Repos are fetched in the background (every 15 minutes by default) so `↓` stays
current.

**Sync with base** (the slot's right-click menu, `<prefix> u`, `velmux sync`)
fetches and rebases the branch onto the base ref, with uncommitted work set aside
and put back. If there are conflicts it backs out, leaves the slot exactly as it
was, and tells you which files: resolve them yourself, or ask the slot's Claude.
Set `sync = "merge"` to merge instead.

## Ports

Each slot gets its own ports, so dev servers in different slots don't collide.
By default slot N gets `PORT = 3000 + 10·N` (slot-2: `3020`), in every pane and
`post_claim` hook in that slot. Your checkout is left alone. The port shows in
the header (`slot-2 :3020`) and `velmux status`, and the slot's right-click menu
opens `http://localhost:<port>`.

Add variables or move the block with [`[ports]`](configuration.md#ports), e.g.
`RCT_METRO_PORT` for Expo. Outside velmux, `eval "$(velmux env)"` in a slot (or
`velmux env >> .envrc` for direnv) sets the same variables.

## Pull requests

With the GitHub CLI (`gh`) installed and signed in, velmux checks the PRs of
your claimed and parked branches about once a minute:

| | |
|---|---|
| `#142✓` | checks passing |
| `#142✗` | checks failing |
| `#142…` | checks running |
| `#142⇡ · ⏏ free` | merged: click **⏏ free** to release the slot |

You get a notification when a PR merges or its checks start failing. The slot's
right-click menu has **push & open PR** (pushes the branch and opens GitHub's
new-PR page; `<prefix> P`), then **open PR**, **open checks**, **copy PR link**,
and when checks fail, **send failures to Claude**: it asks the slot's Claude to
read `gh pr checks` and `gh run view --log-failed` and fix them.

Once the PR has merged, **release** moves to the top of the menu, and the branch
isn't parked (there's nothing left to resume, unless it had uncommitted changes).
