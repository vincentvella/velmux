# Workstreams

Every piece of work in velmux is a **workstream**: one Claude, one tab, and the
slots it holds, from one repo or several (an API change and the app that uses
it). Repos are where slots come from; the workstream is what you work in.

```
WORKSTREAMS                  +
◆ Saved cards checkout       ●
├ ▪ feat/saved-cards
│   @2 webapp · #142✓
├ ▪ feat/saved-cards
│   @1 api · ↓3
└ ▫ feat/card-icons  2 files · 1h
◇ Checkout     2 branches · 3h

POOL
webapp                3/5 free

SCRATCH                      +
scratch                      ○
```

Filled is live and hollow parked: a diamond is a workstream (`◆`, `◇`
released with work parked), a square a slot (`▪`, `▫` a branch parked from
it). `⌂` is a repo's checkout.

A slot shows only under its workstream. A workstream's row sums up its slots'
pull requests: `3 PR ✗1 ▸1 ⇡1` (how many, failing checks, checks still running,
merged), or `3 PR✓` when every open one passes (the check on the count: a
`✓` on its own is a Claude that finished); its menu's **open all PRs** opens
each in your browser; **sync all slots** brings every slot that's behind its
base up to date, and **push & open PRs** pushes every slot that has no PR yet
and opens one for each. Once every slot's PR has merged, it says so (a
notification) and its row shows **⏏ release**: a click hands it all back.

## How one starts

- **A Claude in a repo's checkout claims a slot** (`velmux claim <branch>`):
  the claim makes a workstream holding the slot, and the Claude moves into it
  as its one Claude.

Workstreams have English names: the claiming Claude's own title for its
conversation ("Saved cards checkout"), else one made from the branch
(`feat/saved-cards` is "Saved cards"). **rename workstream** (its menu, or
`<prefix> W`), or `velmux workstream --rename "<new name>"` (inside it, or
`velmux workstream "<name>" --rename …` from anywhere), renames it everywhere:
in velmux, for its Claude, and for `velmux workstream`. `velmux workstream
"<name>" --remove` removes one that's empty (no slots, nothing open in it);
for anything else, release it or close what's open first.
- **You claim a slot** (`<prefix> n`, a repo's menu): a workstream of its own,
  with its Claude started.
- **A scratch session** (`<prefix> S`, or the `+` on the Scratch heading),
  listed under **Scratch**, is a workstream not promoted yet. Its Claude talks,
  plans and explores, and claims the first slot (`velmux claim <branch> --repo
  <repo>`) as soon as the work belongs in a repo: the session is then promoted
  to a workstream, for good, and takes the change's name. **make it a
  workstream…** in its menu promotes it by hand.
- **The `+` on the Workstreams heading** starts a workstream with a name of your
  choosing, and no slots yet.

A workstream stays a workstream, with its tab and its Claude, whether it holds
slots or not.
- A slot claimed outside velmux (`velmux claim` in a plain terminal) gets a
  workstream of its own the next time velmux looks.

## One Claude, one tab

A workstream has **one Claude**, started when you make it. Asking for another
there (or on one of its slots) takes you to that one. It has **one tab**:
shells, dev servers and editors open as splits in it (**shell here** on a slot
opens one working in that slot, with its `$PORT`), and asking for a new tab
there says so. Repos' checkouts keep their tabs.

## Its folder

Its folder (`.pools/.persistent/ws-<id>/`, next to the repos' pools; the id is
random, so a later workstream of the same name never shares its conversation)
holds a link to each of its slots, named after the repo (`webapp/`, `api/`;
`webapp-2/` for a second slot from the same repo), so its Claude sees every
repo as a subfolder, and has each slot in reach. velmux also writes a
`CLAUDE.md` there naming the slots and importing each repo's own `CLAUDE.md`,
so their instructions load from the start. Panes there get
`$VELMUX_WORKSTREAM`.

## Parked branches

A slot released from a workstream on its own (`velmux release` in it, from
anywhere) parks its branch with the workstream: `▫ feat/x` under it. Click it
to **resume** it back into that workstream, or **discard changes…**. Releasing
the whole workstream takes its parked branches along.

## Moving slots between workstreams

- Its Claude brings in another repo with `velmux claim <branch> --repo <repo>`
  (the repo's name in velmux, or its path; without `--repo`, the repo of the
  slot it's working in, or the workstream's only repo). The slot is linked in
  the folder and the pane stays put. From a repo's checkout,
  `velmux claim <branch> --workstream <name>` claims a slot into a workstream
  (making it if needed) instead of moving there.
- Right-click a slot: **move to workstream…** picks another (or a new one);
  **move to its own workstream** takes it out of one holding several. Dragging
  a slot onto a workstream does the same, and onto the repos gives it one of
  its own.
- A workstream a slot leaves empty goes; its Claude's conversation is kept
  with the slot, and comes back if the slot moves out on its own again.

## From the command line

`velmux workstream` shows the one you're in (or `velmux workstream <name>`, or
all of them): each slot's repo, slot, branch, path, and how it stands (`*`
uncommitted changes, `↓` behind / `↑` ahead its base). `--json` for scripts and
agents.

## Done

Right-click the workstream: **release workstream…** hands back every slot in
it (unfinished work is parked, as a release does) and removes it. Its panes
close with it: its Claude's conversation is kept with it, to resume.
`velmux release` from its Claude does the same when it holds one slot; with
several, it releases the slot the pane is working in. Released with
work still unfinished, it's kept as one, folder and all:
`◇ checkout   2 branches · 3h` under Workstreams. Click it for **resume
workstream**: it's made again in the same folder, every branch still parked is
claimed back into it with its work, and its Claude resumes its conversation
there. **discard its parked changes…** drops the parked work (the branches are
kept). Its folder goes once nothing is working in it and it isn't kept to
resume.
