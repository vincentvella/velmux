//! Workstreams: slots from one or more repos, grouped as one piece of work.
//! A workstream is a place of its own (a folder in the unclassified group,
//! like a scratch session) whose folder links to each of its slots, named
//! after its repo, so its one Claude, started there, reaches every one. Its
//! slots leave their repo's list in the sidebar and show under it instead.
//! The folder (`.pools/.persistent/<random id>`) outlives a release while the
//! workstream is parked, so that Claude's conversation resumes where it ran.

use super::*;

/// What an agent in a workstream is told.
pub(super) const PROMPT: &str = "You are running inside velmux, in the workstream \"{name}\": one piece of \
     work, which can hold slots from several repos. This folder holds a link to each of its slots, named after the \
     repo (a git worktree on its own branch, dependencies installed); make your changes inside those subfolders, \
     committing in each repo's own git. Before changing any repo's code, claim a slot for it here with `velmux \
     claim <short-branch-name> --repo <repo name>` (it's linked into this folder); never edit a repo's checkout. \
     If this workstream has no slots yet it's a scratch session: talk, plan, explore, and claim the first slot \
     as soon as the work turns out to belong in a repo. Don't release the slots yourself: the user releases the \
     workstream when it's done.";

impl App {
    /// Start a new workstream's Claude in it, without leaving where you are.
    pub(super) fn start_workstream_agent(&mut self, ws: &Loc) {
        match self.launch(ws, Kind::Agent, LaunchOpts::default()) {
            Ok(id) => {
                self.insert_into_view(ws, id, None);
                self.relayout();
            }
            Err(e) => self.say(e),
        }
    }

    /// `name` as a `&'static str` for a menu row; each distinct one is kept once.
    pub(super) fn intern(&mut self, name: &str) -> &'static str {
        if let Some(s) = self.interned.get(name) {
            return s;
        }
        let s: &'static str = Box::leak(name.to_string().into_boxed_str());
        self.interned.insert(name.to_string(), s);
        s
    }

    /// The folder a place is (scratch session or workstream), if it's one.
    pub fn folder(&self, loc: &Loc) -> Option<&Folder> {
        let id = loc.slot.as_ref()?;
        self.projects.get(loc.project).filter(|p| p.is_unclassified())?.folders.iter().find(|f| &f.id == id)
    }

    pub(super) fn folder_mut(&mut self, loc: &Loc) -> Option<&mut Folder> {
        let id = loc.slot.clone()?;
        self.projects.get_mut(loc.project).filter(|p| p.is_unclassified())?.folders.iter_mut().find(|f| f.id == id)
    }

    pub fn is_workstream(&self, loc: &Loc) -> bool {
        self.folder(loc).is_some_and(|f| f.members.is_some())
    }

    /// Every workstream, in sidebar order.
    pub fn workstreams(&self) -> Vec<Loc> {
        self.projects
            .iter()
            .enumerate()
            .filter(|(_, p)| p.is_unclassified() && !p.removed)
            .flat_map(|(i, p)| p.folders.iter().filter(|f| f.members.is_some()).map(move |f| Loc { project: i, slot: Some(f.id.clone()) }))
            .collect()
    }

    /// A workstream's slots, as places (ones whose repo isn't open are left out).
    pub fn members(&self, ws: &Loc) -> Vec<Loc> {
        let Some(members) = self.folder(ws).and_then(|f| f.members.as_ref()) else { return Vec::new() };
        members
            .iter()
            .filter_map(|m| {
                let project = self.projects.iter().position(|p| !p.removed && p.base() == Some(m.base.as_path()))?;
                Some(Loc { project, slot: Some(m.slot.clone()) })
            })
            .collect()
    }

    /// The pull requests of a workstream's slots (the ones that have one).
    pub fn workstream_prs(&self, ws: &Loc) -> Vec<&velmux_pool::gh::Pr> {
        self.members(ws)
            .iter()
            .filter_map(|m| {
                let project = &self.projects[m.project];
                let branch = project.slots.iter().find(|s| Some(&s.id) == m.slot.as_ref())?.branch.as_ref()?;
                project.prs.get(branch)
            })
            .collect()
    }

    /// The workstream's one Claude: its live agent pane (or one just started,
    /// before its agent is seen).
    pub fn workstream_agent(&self, ws: &Loc) -> Option<u64> {
        let just_started = |p: &Pane| p.started_at.elapsed().is_ok_and(|e| e < Duration::from_secs(10));
        self.panes.iter().find(|p| &p.loc == ws && (p.agent.is_some() || (p.kind == Kind::Agent && just_started(p)))).map(|p| p.id)
    }

    /// Show the workstream's Claude, starting it if it has none.
    pub(super) fn open_workstream_agent(&mut self, ws: Loc, opts: LaunchOpts) {
        match self.workstream_agent(&ws) {
            Some(id) => {
                if let Some(view) = self.views.get_mut(&ws) {
                    if let Some(t) = view.tab_of(id) {
                        view.set_active(t);
                    }
                }
                self.focus = Some(id);
                self.current = Some(ws);
                self.full_redraw = true;
            }
            None => self.spawn_with(ws, Kind::Agent, None, opts),
        }
    }

    /// The repo a claim in workstream `ws` from `pane` means when it names
    /// none: the one whose slot the pane is working in, else its only repo.
    fn default_repo(&self, ws: &Loc, pane: u64) -> Option<usize> {
        let members = self.members(ws);
        let cwd = self.pane(pane).and_then(Pane::working_dir);
        if let Some(m) = members.iter().find(|m| self.loc_cwd(m).zip(cwd.as_ref()).is_some_and(|(d, c)| c.starts_with(d))) {
            return Some(m.project);
        }
        let mut repos: Vec<usize> = members.iter().map(|m| m.project).collect();
        repos.dedup();
        (repos.len() == 1).then(|| repos[0])
    }

    /// The slot a slot action (sync, its PR, its port) means here: the place
    /// itself, or in a workstream its only slot, or the one the focused pane
    /// is working in.
    pub(super) fn slot_here(&self) -> Option<Loc> {
        let loc = self.current_loc()?;
        if !self.is_workstream(&loc) {
            return Some(loc);
        }
        let members = self.members(&loc);
        if members.len() == 1 {
            return members.into_iter().next();
        }
        let cwd = self.focused().and_then(Pane::working_dir)?;
        members.into_iter().find(|m| self.loc_cwd(m).is_some_and(|d| cwd.starts_with(&d)))
    }

    /// A workstream slot's own conversations, parked when it joined.
    pub(super) fn member_sessions(&self, slot: &Loc) -> Vec<String> {
        let (Some(ws), Some(base)) = (self.workstream_of(slot), self.projects.get(slot.project).and_then(|p| p.base())) else { return Vec::new() };
        let members = self.folder(&ws).and_then(|f| f.members.as_ref());
        members.and_then(|m| m.iter().find(|m| m.base == base && Some(&m.slot) == slot.slot.as_ref())).map(|m| m.sessions.clone()).unwrap_or_default()
    }

    /// Every slot in the workstream has a PR, and all of them have merged:
    /// it's done, and ready to release.
    pub fn workstream_ready(&self, ws: &Loc) -> bool {
        let members = self.members(ws);
        let prs = self.workstream_prs(ws);
        !members.is_empty() && prs.len() == members.len() && prs.iter().all(|p| p.state == velmux_pool::gh::PrState::Merged)
    }

    /// The workstream a repo's slot is in, if any.
    pub fn workstream_of(&self, slot: &Loc) -> Option<Loc> {
        let base = self.projects.get(slot.project)?.base()?;
        let id = slot.slot.as_ref()?;
        self.workstreams().into_iter().find(|ws| {
            self.folder(ws).and_then(|f| f.members.as_ref()).is_some_and(|m| m.iter().any(|m| m.base == base && &m.slot == id))
        })
    }

    /// Where workstream folders go: beside the repos' pools (`.pools/.persistent`),
    /// and, for `legacy`, where older velmux put them (named after the workstream).
    fn workstreams_root(&self, legacy: bool) -> PathBuf {
        let name = if legacy { ".workstreams" } else { ".persistent" };
        self.projects
            .iter()
            .find_map(|p| p.pool.as_ref().and_then(|pool| pool.dir.parent().map(|d| d.join(name))))
            .or_else(|| paths::state_dir().ok().map(|d| d.join(&name[1..])))
            .unwrap_or_else(|| PathBuf::from(format!("/tmp/velmux-{}", &name[1..])))
    }

    /// A new, empty workstream called `name`, in folder `dir` (a parked one's,
    /// resumed) or a fresh one.
    pub(super) fn new_workstream(&mut self, name: &str, dir: Option<PathBuf>) -> Option<Loc> {
        // (Its folder has a name of its own, so a branch's slashes can stay.)
        let name = name.trim().trim_start_matches('.').to_string();
        if name.is_empty() {
            return None;
        }
        let project = self.unclassified();
        self.projects[project].removed = false;
        let mut id = name.clone();
        let mut n = 2;
        while self.projects[project].folders.iter().any(|f| f.id == id) {
            id = format!("{name} {n}");
            n += 1;
        }
        // A random folder name: its conversation's transcripts are kept by
        // folder, so a later workstream of the same name doesn't pick them up.
        let dir = dir.unwrap_or_else(|| self.workstreams_root(false).join(format!("ws-{}", &session::new_session_id()[..8])));
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.say(format!("can't make {}: {e}", dir.display()));
            return None;
        }
        self.projects[project].folders.push(Folder { id: id.clone(), path: dir, members: Some(Vec::new()), scratch: false, parked: Vec::new() });
        self.save();
        Some(Loc { project, slot: Some(id) })
    }

    /// Put a repo's slot into workstream `ws` (out of any other it was in).
    pub(super) fn add_to_workstream(&mut self, ws: &Loc, slot: &Loc) {
        let (Some(base), Some(id)) = (self.projects.get(slot.project).and_then(|p| p.base()).map(Path::to_path_buf), slot.slot.clone()) else {
            return;
        };
        // The workstream has one Claude: the slot's own conversations (in the
        // slot, or in the workstream it leaves empty) are parked with it, to
        // come back if it leaves; that workstream's other panes come along,
        // and it goes.
        let mut sessions = Vec::new();
        let mut emptied = None;
        if let Some(old) = self.workstream_of(slot) {
            if &old == ws {
                return;
            }
            self.remove_from_workstream(slot);
            if self.members(&old).is_empty() {
                emptied = Some(old);
            }
        }
        let agent = |p: &Pane| p.agent.is_some() || p.kind == Kind::Agent;
        let from = |p: &Pane| &p.loc == slot || emptied.as_ref() == Some(&p.loc);
        for pane in self.panes.iter_mut().filter(|p| from(p) && agent(p)) {
            sessions.extend(pane.session.clone());
            pane.kill();
        }
        if let Some(f) = self.folder_mut(ws) {
            if let Some(members) = f.members.as_mut() {
                members.push(session::Member { base, slot: id, sessions });
            }
            // A scratch session given a slot is a workstream now, for good.
            f.scratch = false;
        }
        self.link_workstream(ws);
        if let Some(old) = emptied {
            let others: Vec<u64> = self.panes.iter().filter(|p| p.loc == old && !agent(p)).map(|p| p.id).collect();
            for pane in others {
                self.move_pane(pane, ws.clone());
            }
            self.remove_workstream(old);
        }
        self.full_redraw = true;
        self.save();
    }

    /// Every slot is in a workstream: one claimed on its own (by hand, by a
    /// Claude in a repo's checkout, or outside velmux) gets one of its own,
    /// called `name` (the claiming Claude's title for its conversation) or
    /// after its branch, in English; the panes open in it move there.
    pub(super) fn wrap_slot(&mut self, slot: &Loc, name: Option<String>) -> Option<Loc> {
        if let Some(ws) = self.workstream_of(slot) {
            return Some(ws);
        }
        let project = self.projects.get(slot.project)?;
        let base = project.base()?.to_path_buf();
        let id = slot.slot.clone()?;
        let branch = project.slots.iter().find(|s| s.id == id).and_then(|s| s.branch.clone());
        let name = name.or_else(|| branch.as_deref().map(english_name)).unwrap_or_else(|| format!("{} {}", project.name(), id.replace('-', " ")));
        let ws = self.new_workstream(&name, None)?;
        if let Some(members) = self.folder_mut(&ws).and_then(|f| f.members.as_mut()) {
            members.push(session::Member { base, slot: id, sessions: Vec::new() });
        }
        self.link_workstream(&ws);
        let here: Vec<u64> = self.panes.iter().filter(|p| &p.loc == slot).map(|p| p.id).collect();
        for pane in here {
            self.move_pane(pane, ws.clone());
        }
        if self.current.as_ref() == Some(slot) {
            self.current = Some(ws.clone());
        }
        self.full_redraw = true;
        self.save();
        Some(ws)
    }

    /// Rename a workstream (its name is how velmux, its Claude and the CLI
    /// know it): everything keyed by it follows. The new one, made unique.
    pub(super) fn rename_workstream(&mut self, ws: &Loc, name: &str) -> Loc {
        let name = name.trim();
        if name.is_empty() || ws.slot.as_deref() == Some(name) {
            return ws.clone();
        }
        let taken = |id: &str| self.projects[ws.project].folders.iter().any(|f| f.id == id);
        let (mut id, mut n) = (name.to_string(), 2);
        while taken(&id) {
            id = format!("{name} {n}");
            n += 1;
        }
        if let Some(f) = self.folder_mut(ws) {
            f.id = id.clone();
        }
        let to = Loc { project: ws.project, slot: Some(id) };
        if let Some(mut view) = self.views.remove(ws) {
            view.name = None; // (a label would hide the new name)
            self.views.insert(to.clone(), view);
        }
        for p in self.panes.iter_mut().filter(|p| &p.loc == ws) {
            p.loc = to.clone();
        }
        for target in self.claim_into.values_mut().filter(|t| *t == ws) {
            *target = to.clone();
        }
        if self.current.as_ref() == Some(ws) {
            self.current = Some(to.clone());
        }
        self.link_workstream(&to);
        self.name_conversations();
        self.full_redraw = true;
        self.save();
        to
    }

    /// A scratch session (one velmux named) whose Claude just claimed its
    /// first slot is that change's workstream now: it takes the change's name
    /// (its Claude's title for the conversation, else the branch's).
    pub(super) fn name_after_first_slot(&mut self, ws: &Loc) -> Loc {
        let auto = ws.slot.as_deref().is_some_and(auto_scratch_name);
        let members = self.members(ws);
        let branch = members.first().and_then(|m| self.projects[m.project].slots.iter().find(|s| Some(&s.id) == m.slot.as_ref())).and_then(|s| s.branch.clone());
        // Its Claude's own title for the conversation, else the branch's name.
        let title = self.workstream_agent(ws).and_then(|p| self.pane_title(p));
        match title.or_else(|| branch.as_deref().map(english_name)) {
            Some(name) if auto && members.len() == 1 => self.rename_workstream(ws, &name),
            _ => ws.clone(),
        }
    }

    /// Take a slot out of its workstream into one of its own.
    pub(super) fn split_out(&mut self, slot: &Loc) {
        if self.workstream_of(slot).is_some_and(|ws| self.members(&ws).len() > 1) {
            self.remove_from_workstream(slot);
            self.wrap_slot(slot, None);
        } else {
            self.toast("it's the only slot in its workstream");
        }
    }

    /// Take a slot out of its workstream.
    pub(super) fn remove_from_workstream(&mut self, slot: &Loc) {
        let Some(ws) = self.workstream_of(slot) else { return };
        let base = self.projects[slot.project].base().map(Path::to_path_buf);
        let sessions = self.member_sessions(slot);
        if let Some(members) = self.folder_mut(&ws).and_then(|f| f.members.as_mut()) {
            members.retain(|m| Some(&m.base) != base.as_ref() || Some(&m.slot) != slot.slot.as_ref());
        }
        self.link_workstream(&ws);
        // Its own conversations, parked when it joined, come back to it.
        let still_claimed = self.projects[slot.project].slots.iter().any(|s| Some(&s.id) == slot.slot.as_ref() && s.status == Status::InUse);
        if !sessions.is_empty() && still_claimed {
            self.resume_sessions(slot.clone(), &sessions);
        }
        self.full_redraw = true;
        self.save();
    }

    /// What a workstream's folder should link to: (link name, slot path). A
    /// repo's name, or `<repo>-<n>` when it has more than one slot in it.
    fn workstream_links(&self, ws: &Loc) -> Vec<(String, PathBuf)> {
        let members = self.members(ws);
        members
            .iter()
            .filter_map(|m| {
                let project = &self.projects[m.project];
                let id = m.slot.as_ref()?;
                let path = project.slots.iter().find(|s| &s.id == id).map(|s| s.path.clone())?;
                let shared = members.iter().filter(|o| o.project == m.project).count() > 1;
                let name = if shared { format!("{}-{}", project.name(), id.trim_start_matches("slot-")) } else { project.name().to_string() };
                Some((name, path))
            })
            .collect()
    }

    /// Make a workstream's folder link to exactly its slots (other links go;
    /// anything else in it is left alone), and its `CLAUDE.md` say so.
    pub(super) fn link_workstream(&self, ws: &Loc) {
        let Some(dir) = self.folder(ws).map(|f| f.path.clone()) else { return };
        let want = self.workstream_links(ws);
        write_claude_md(&dir, ws.slot.as_deref().unwrap_or_default(), &want);
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let is_link = std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink());
            let name = entry.file_name().to_string_lossy().into_owned();
            let keep = want.iter().any(|(n, target)| *n == name && velmux_pool::sys::read_link(&path).is_ok_and(|t| &t == target));
            if is_link && !keep {
                let _ = velmux_pool::sys::remove_link(&path);
            }
        }
        for (name, target) in want {
            let link = dir.join(&name);
            if std::fs::symlink_metadata(&link).is_err() {
                let _ = velmux_pool::sys::symlink(&target, &link);
            }
        }
    }

    /// A pane's program is working in `dir` (or under it).
    fn in_use(&self, dir: &Path) -> bool {
        self.panes.iter().any(|p| p.fg.cwd.as_ref().is_some_and(|c| c.starts_with(dir)))
    }

    /// A workstream's folder is still wanted: it's open, or parked (to resume in).
    fn kept_dir(&self, dir: &Path) -> bool {
        self.workstreams().iter().any(|w| self.folder(w).is_some_and(|f| f.path == dir)) || self.parked_workstreams.iter().any(|p| p.path.as_deref() == Some(dir))
    }

    /// Folders left by removed (or forgotten) workstreams, once nothing runs in them.
    fn sweep_workstream_dirs(&self) {
        for root in [self.workstreams_root(false), self.workstreams_root(true)] {
            for entry in std::fs::read_dir(&root).into_iter().flatten().flatten() {
                let dir = entry.path();
                if dir.is_dir() && !self.kept_dir(&dir) && !self.in_use(&dir) {
                    drop_workstream_dir(&dir);
                }
            }
        }
    }

    /// After a refresh: slots that were released (or are gone) leave their
    /// workstream. Repos whose slots aren't known yet are left alone.
    pub(super) fn prune_workstreams(&mut self) {
        self.sweep_workstream_dirs();
        // Slots released (or gone) leave their workstream; first, so a
        // workstream released this way keeps its parked branch as its own.
        for ws in self.workstreams() {
            let before = self.folder(&ws).and_then(|f| f.members.clone()).unwrap_or_default();
            let keep: Vec<session::Member> = before
                .iter()
                .filter(|m| {
                    let Some(project) = self.projects.iter().find(|p| !p.removed && p.base() == Some(m.base.as_path())) else { return true };
                    if project.slots.is_empty() {
                        return true;
                    }
                    project.slots.iter().any(|s| s.id == m.slot && s.status == Status::InUse)
                })
                .cloned()
                .collect();
            if keep.len() != before.len() {
                // A slot released from it parks its branch with it (to resume
                // back into it); the workstream stays, slots or not.
                let parked: Vec<(PathBuf, String)> = before
                    .iter()
                    .filter(|m| !keep.contains(m))
                    .filter_map(|m| {
                        let project = self.projects.iter().find(|p| !p.removed && p.base() == Some(m.base.as_path()))?;
                        // (Parked just now, by this release: not an older branch from that slot.)
                        let recent = |w: &&velmux_pool::ParkedView| velmux_pool::state::now().saturating_sub(w.parked_at) < 300;
                        let w = project.parked.iter().filter(|w| w.slot == m.slot).filter(recent).max_by_key(|w| w.parked_at)?;
                        Some((m.base.clone(), w.branch.clone()))
                    })
                    .collect();
                if let Some(f) = self.folder_mut(&ws) {
                    f.members = Some(keep);
                    for p in parked {
                        if !f.parked.contains(&p) {
                            f.parked.push(p);
                        }
                    }
                }
                self.link_workstream(&ws);
                self.save();
            } else {
                // Slot paths may have changed (or the folder been cleared): keep links right.
                self.link_workstream(&ws);
            }
        }        self.prune_owned_parked();
        // Every slot and parked branch belongs to a workstream.
        // (A claim in flight wraps its own slot when it's done; a slot being
        // released is still claimed until the release finishes.)
        let busy = self.jobs.iter().any(|(k, _)| k.starts_with("claim ") || k.starts_with("release "));
        if !busy {
            self.wrap_parked_branches();
            let loose: Vec<Loc> = self
                .projects
                .iter()
                .enumerate()
                .filter(|(_, p)| !p.removed && !p.is_unclassified())
                .flat_map(|(i, p)| p.slots.iter().filter(|s| s.status == Status::InUse).map(move |s| Loc { project: i, slot: Some(s.id.clone()) }))
                .filter(|l| self.workstream_of(l).is_none())
                .collect();
            for slot in loose {
                self.wrap_slot(&slot, None);
            }
        }
        self.prune_parked_workstreams();
        for ws in self.workstreams() {
            self.one_tab(&ws);
            // Named after its branch (by an earlier velmux): an English name.
            let members = self.members(&ws);
            let branch = members.first().and_then(|m| self.projects[m.project].slots.iter().find(|s| Some(&s.id) == m.slot.as_ref())).and_then(|s| s.branch.clone());
            if let Some(b) = branch.filter(|b| members.len() == 1 && ws.slot.as_deref() == Some(b.as_str()) && b.contains('/')) {
                self.rename_workstream(&ws, &english_name(&b));
            }
        }
    }

    /// Hand back every slot in a workstream (parking unfinished work as a
    /// release does), then remove it. Panes open in its slots move back to
    /// their repo's checkout, still running, as `velmux release` does for one;
    /// their conversations are also kept with the parked branch.
    pub(super) fn release_workstream(&mut self, ws: Loc) {
        let members = self.members(&ws);
        let n = members.len();
        // Kept to bring it back as a whole: its branches (shown while any is
        // still parked) and its own conversations.
        let branches: Vec<(PathBuf, String)> = members
            .iter()
            .filter_map(|m| {
                let project = &self.projects[m.project];
                let branch = project.slots.iter().find(|s| Some(&s.id) == m.slot.as_ref())?.branch.clone()?;
                Some((project.base()?.to_path_buf(), branch))
            })
            .collect();
        let sessions: Vec<String> = self.panes.iter().filter(|p| p.loc == ws).filter_map(|p| p.session.clone()).collect();
        // Its own parked branches go with it, to come back with it.
        let mut branches = branches;
        branches.extend(self.folder(&ws).map(|f| f.parked.clone()).unwrap_or_default());
        if !branches.is_empty() {
            let name = ws.slot.clone().unwrap_or_default();
            let path = self.folder(&ws).map(|f| f.path.clone());
            self.parked_workstreams.retain(|p| p.name != name);
            self.parked_workstreams.push(session::ParkedWorkstream { name, branches, sessions: sessions.clone(), parked_at: velmux_pool::state::now(), path });
        }
        // The workstream's own panes (the conversation that worked across the
        // repos) go to its first repo's checkout, still running.
        let to = members.first().map(|m| Loc { project: m.project, slot: None });
        for slot in members {
            // Its Claude goes with each branch too (claimed back by hand, it returns).
            self.release_moving_panes(slot, sessions.clone());
        }
        if let Some(to) = to {
            let own: Vec<(u64, Option<Loc>)> = self.panes.iter().filter(|p| p.loc == ws).map(|p| (p.id, p.home.clone())).collect();
            for (id, home) in &own {
                let dest = home.clone().filter(|h| !self.projects[h.project].removed).unwrap_or_else(|| to.clone());
                if let Some(p) = self.panes.iter_mut().find(|p| p.id == *id) {
                    p.home = None;
                }
                self.move_pane(*id, dest);
            }
            if !own.is_empty() && self.current.as_ref() == Some(&ws) {
                self.go_to(to);
            }
        }
        self.remove_workstream(ws.clone());
        self.say(format!("released {n} slot(s) and removed {}", ws.slot.unwrap_or_default()));
    }

    /// `velmux workstream --remove`: remove workstream `name`, when it's
    /// empty: no slots (release it first) and nothing open in it (closing its
    /// Claude is for you to do, not a command line). Its parked branches, if
    /// any, become a parked workstream of their own.
    pub(super) fn remove_workstream_for(&mut self, name: &str) -> String {
        let Some(ws) = self.workstreams().into_iter().find(|w| w.slot.as_deref() == Some(name)) else {
            return format!("error: no workstream {name:?}");
        };
        let slots = self.members(&ws).len();
        if slots > 0 {
            return format!("error: {name} holds {slots} slot(s): release it first (its menu, or `velmux release` from its Claude)");
        }
        let panes = self.panes.iter().filter(|p| p.loc == ws).count();
        if panes > 0 {
            return format!("error: {name} has {panes} pane(s) open (its Claude?): close them first, or remove it from its menu");
        }
        self.remove_workstream(ws);
        format!("removed {name}")
    }

    /// Remove a workstream: its panes close, its slots go back to their repos,
    /// its folder's links go (and the folder, if that leaves it empty).
    pub(super) fn remove_workstream(&mut self, ws: Loc) {
        let dir = self.folder(&ws).map(|f| f.path.clone());
        if let Some(f) = self.folder_mut(&ws) {
            f.members = Some(Vec::new());
        }
        self.link_workstream(&ws);
        self.close_panes_where(|p| p.loc == ws);
        if let (Some(id), Some(project)) = (&ws.slot, self.projects.get_mut(ws.project)) {
            project.folders.retain(|f| &f.id != id);
        }
        // Its folder goes once nothing runs in it (a pane moved out may still;
        // `prune_workstreams` takes it then), unless it's parked to resume.
        if let Some(dir) = dir.filter(|d| !self.in_use(d) && !self.kept_dir(d)) {
            drop_workstream_dir(&dir);
        }
        self.views.remove(&ws);
        self.leave(&ws);
        self.full_redraw = true;
        self.save();
    }

    /// `velmux claim` from a pane ([`ClientMsg::ClaimInto`]): which repo (by
    /// `repo`, else the pane's own), and which workstream (`workstream`,
    /// made if it doesn't exist, else the one the pane is in). For a
    /// workstream the slot joins it and the pane stays; otherwise the pane
    /// moves into the slot, as a plain claim does (for good with `rehome`: a
    /// release leaves it at that repo's checkout, not where it came from).
    pub(super) fn claim_into_for(&mut self, pane: u64, branch: Option<String>, repo: Option<String>, workstream: Option<String>, rehome: bool, mut stream: UnixStream) {
        let mut fail = |msg: String| {
            let _ = ServerMsg::Reply(format!("error: {msg}")).write(&mut stream);
        };
        let Some(here) = self.pane(pane).map(|p| p.loc.clone()) else { return fail("that pane isn't in velmux".into()) };
        let ws = match &workstream {
            Some(name) => match self.workstreams().into_iter().find(|w| w.slot.as_deref() == Some(name.as_str())) {
                Some(ws) => Some(ws),
                None => match self.new_workstream(name, None) {
                    Some(ws) => {
                        self.start_workstream_agent(&ws);
                        Some(ws)
                    }
                    None => return fail(format!("can't make a workstream called {name:?}")),
                },
            },
            None => self.is_workstream(&here).then(|| here.clone()).or_else(|| self.workstream_of(&here)),
        };
        let project = match &repo {
            Some(r) => match self.repo_named(r) {
                Some(p) => p,
                None => {
                    let open: Vec<&str> = self.projects.iter().filter(|p| !p.removed && !p.is_unclassified()).map(|p| p.name()).collect();
                    return fail(format!("no repo {r:?} in velmux (open: {}); give its path, or add it as a space", open.join(", ")));
                }
            },
            None if !self.projects[here.project].is_unclassified() => here.project,
            // In a workstream: the repo of the slot this pane works in, or its only repo.
            None => match ws.as_ref().and_then(|ws| self.default_repo(ws, pane)) {
                Some(p) => p,
                None => return fail("say which repo the slot is in: velmux claim <branch> --repo <repo>".into()),
            },
        };
        let for_pane = Some((pane, stream));
        match ws {
            Some(ws) => {
                if let Some(job) = self.claim_in(project, branch, for_pane) {
                    self.claim_into.insert(job, ws);
                }
            }
            None => {
                if let Some(job) = self.claim_in(project, branch, for_pane).filter(|_| rehome) {
                    self.rehome.insert(job);
                }
            }
        }
    }

    /// An open repo by name, or the repo a path is in (its checkout, one of
    /// its slots, a workstream's link to one); a repo that isn't open yet is
    /// added as a space.
    pub(super) fn repo_named(&mut self, r: &str) -> Option<usize> {
        let open = |p: &Project| !p.removed && !p.is_unclassified();
        if let Some(i) = self.projects.iter().position(|p| open(p) && p.name() == r) {
            return Some(i);
        }
        let path = Path::new(r);
        if !path.is_absolute() {
            return None;
        }
        let pool = Pool::discover(Env::from_process().ok()?, path).ok()?;
        if let Some(i) = self.projects.iter().position(|p| p.base() == Some(pool.base.as_path())) {
            self.projects[i].removed = false;
            return Some(i);
        }
        self.projects.push(Project::repo(pool));
        self.refresh_slots();
        Some(self.projects.len() - 1)
    }

    /// An open workstream's parked branches that aren't parked any more
    /// (resumed, discarded, merged) leave it. (An earlier velmux parked a
    /// workstream's branch as a parked workstream of the same name: it joins it.)
    fn prune_owned_parked(&mut self) {
        let open: Vec<(String, Loc)> = self.workstreams().into_iter().filter_map(|w| Some((w.slot.clone()?, w))).collect();
        let mut adopted = Vec::new();
        for (k, pw) in self.parked_workstreams.iter().enumerate() {
            if let (None, Some((_, ws))) = (&pw.path, open.iter().find(|(name, _)| *name == pw.name)) {
                adopted.push((k, ws.clone(), pw.branches.clone()));
            }
        }
        for (k, ws, branches) in adopted.into_iter().rev() {
            self.parked_workstreams.remove(k);
            if let Some(f) = self.folder_mut(&ws) {
                for b in branches {
                    if !f.parked.contains(&b) {
                        f.parked.push(b);
                    }
                }
            }
        }
        let still = |app: &App, (base, branch): &(PathBuf, String)| {
            match app.projects.iter().find(|p| !p.removed && p.base() == Some(base.as_path())) {
                Some(p) if !p.slots.is_empty() => p.parked.iter().any(|w| &w.branch == branch),
                _ => true, // not loaded yet: leave it
            }
        };
        for (_, ws) in open {
            let Some(parked) = self.folder(&ws).map(|f| f.parked.clone()) else { continue };
            let keep: Vec<(PathBuf, String)> = parked.iter().filter(|p| still(self, p)).cloned().collect();
            if keep.len() != parked.len() {
                if let Some(f) = self.folder_mut(&ws) {
                    f.parked = keep;
                }
                self.full_redraw = true;
                self.save();
            }
        }
    }

    /// The open workstream a parked branch belongs to, if any.
    pub(super) fn owner_of(&self, project: usize, branch: &str) -> Option<Loc> {
        let base = self.projects.get(project)?.base()?;
        self.workstreams().into_iter().find(|ws| self.folder(ws).is_some_and(|f| f.parked.iter().any(|(b, br)| b == base && br == branch)))
    }

    /// A workstream that's still a scratch session (not promoted yet).
    pub fn is_scratch(&self, ws: &Loc) -> bool {
        self.folder(ws).is_some_and(|f| f.members.is_some() && f.scratch)
    }

    /// A parked branch is always part of a workstream: one parked on its own
    /// (outside velmux, or by an earlier velmux) gets a parked one of its own.
    fn wrap_parked_branches(&mut self) {
        let mut add = Vec::new();
        for (i, p) in self.projects.iter().enumerate().filter(|(_, p)| !p.removed && !p.is_unclassified() && !p.slots.is_empty()) {
            let Some(base) = p.base() else { continue };
            for parked in p.parked.iter().filter(|w| !self.in_parked_workstream(i, &w.branch) && self.owner_of(i, &w.branch).is_none()) {
                add.push(session::ParkedWorkstream {
                    name: english_name(&parked.branch),
                    branches: vec![(base.to_path_buf(), parked.branch.clone())],
                    sessions: parked.sessions.clone(),
                    parked_at: parked.parked_at,
                    path: None,
                });
            }
        }
        if !add.is_empty() {
            self.parked_workstreams.extend(add);
            self.full_redraw = true;
            self.save();
        }
    }

    /// A workstream has one tab: panes in any others join it, as splits.
    pub(super) fn one_tab(&mut self, ws: &Loc) {
        let Some(view) = self.views.get_mut(ws) else { return };
        if view.tabs.len() < 2 {
            return;
        }
        let extra: Vec<u64> = view.tabs[1..].iter().flat_map(|t| t.layout.leaves()).collect();
        view.tabs.truncate(1);
        view.set_active(0);
        for id in extra {
            self.insert_into_view(ws, id, None);
        }
        self.relayout();
    }

    /// A parked workstream's branches that are still parked: (repo, branch).
    pub fn parked_branches(&self, i: usize) -> Vec<(usize, String)> {
        let Some(pw) = self.parked_workstreams.get(i) else { return Vec::new() };
        pw.branches
            .iter()
            .filter_map(|(base, branch)| {
                let project = self.projects.iter().position(|p| !p.removed && p.base() == Some(base.as_path()))?;
                self.projects[project].parked.iter().any(|p| &p.branch == branch).then(|| (project, branch.clone()))
            })
            .collect()
    }

    /// A repo's parked branch belongs to a parked workstream (and is listed there).
    pub fn in_parked_workstream(&self, project: usize, branch: &str) -> bool {
        let Some(base) = self.projects.get(project).and_then(|p| p.base()) else { return false };
        self.parked_workstreams.iter().any(|pw| pw.branches.iter().any(|(b, br)| b == base && br == branch))
    }

    /// Bring a parked workstream back: a workstream of the same name, its
    /// parked branches claimed into it (each with its conversations), and its
    /// own conversations, moved in if they're still open, else resumed.
    pub(super) fn resume_parked_workstream(&mut self, i: usize) {
        let branches = self.parked_branches(i);
        if i >= self.parked_workstreams.len() {
            return;
        }
        let pw = self.parked_workstreams.remove(i);
        let Some(ws) = self.new_workstream(&pw.name, pw.path.clone().filter(|p| p.is_dir())) else { return };
        // Its Claude is the workstream's own conversation, resumed below, not
        // each branch's.
        for (project, branch) in &branches {
            if let Some(job) = self.claim_resuming(*project, Some(branch.clone()), None, Vec::new()) {
                self.claim_into.insert(job, ws.clone());
            }
        }
        let open: Vec<String> = pw.sessions.iter().filter(|s| crate::agents::exists(s, &self.claude_dir) || self.live_session_pane(s, None).is_some()).cloned().collect();
        self.go_to(ws.clone());
        if open.is_empty() {
            self.start_workstream_agent(&ws);
        } else {
            self.resume_sessions(ws, &open);
        }
        self.save();
        self.say(format!("resuming {}: {} branch(es)", pw.name, branches.len()));
    }

    /// Parked workstreams with nothing left parked (resumed or discarded one
    /// by one, or merged) go. Repos whose parked work isn't known yet are
    /// left alone.
    pub(super) fn prune_parked_workstreams(&mut self) {
        let before = self.parked_workstreams.len();
        let loaded = |base: &Path| self.projects.iter().any(|p| !p.removed && p.base() == Some(base) && !p.slots.is_empty());
        let keep: Vec<bool> = (0..before)
            .map(|i| {
                let pw = &self.parked_workstreams[i];
                // Just released: its branches are still being parked.
                let fresh = velmux_pool::state::now().saturating_sub(pw.parked_at) < 60;
                fresh || !self.parked_branches(i).is_empty() || pw.branches.iter().any(|(b, _)| !loaded(b))
            })
            .collect();
        let mut k = keep.into_iter();
        self.parked_workstreams.retain(|_| k.next().unwrap_or(true));
        if self.parked_workstreams.len() != before {
            self.save();
        }
    }

    /// Sync every slot in the workstream that's behind its base (rebase or
    /// merge, as each repo's config says), one job for all.
    pub(super) fn sync_workstream(&mut self, ws: &Loc) {
        let work: Vec<(Arc<Pool>, String)> = self
            .members(ws)
            .into_iter()
            .filter_map(|m| {
                let project = &self.projects[m.project];
                let slot = project.slots.iter().find(|s| Some(&s.id) == m.slot.as_ref())?;
                (slot.behind > 0).then(|| Some((project.pool.clone()?, slot.id.clone())))?
            })
            .collect();
        if work.is_empty() {
            return self.toast("every slot in it is up to date");
        }
        self.job_seq += 1;
        let job = format!("sync {}", self.job_seq);
        self.jobs.push((job.clone(), format!("syncing {} slots", work.len())));
        let tx = self.events.clone();
        std::thread::spawn(move || {
            let results: Vec<String> = work.iter().map(|(pool, id)| pool.sync(id, &|_| {}).unwrap_or_else(|e| format!("{}/{id}: {e:#}", pool.name))).collect();
            let _ = tx.send(Event::Synced { job, result: Ok(results.join(" · ")) });
        });
    }

    /// Push every slot in the workstream that has no PR yet and open one for
    /// each (in the browser, to finish), one job for all.
    pub(super) fn push_workstream(&mut self, ws: &Loc) {
        if !velmux_pool::gh::available() {
            return self.say("install the GitHub CLI (gh) for PRs");
        }
        let work: Vec<(PathBuf, String)> = self
            .members(ws)
            .into_iter()
            .filter_map(|m| {
                let project = &self.projects[m.project];
                let slot = project.slots.iter().find(|s| Some(&s.id) == m.slot.as_ref())?;
                let branch = slot.branch.clone()?;
                (!project.prs.contains_key(&branch)).then(|| (slot.path.clone(), branch))
            })
            .collect();
        if work.is_empty() {
            return self.toast("every slot in it has a PR");
        }
        self.job_seq += 1;
        let job = format!("pr {}", self.job_seq);
        self.jobs.push((job.clone(), format!("pushing {} branches", work.len())));
        let tx = self.events.clone();
        std::thread::spawn(move || {
            let results: Vec<String> = work
                .iter()
                .map(|(dir, branch)| match velmux_pool::gh::push_and_open(dir, branch) {
                    Ok(_) => format!("pushed {branch}"),
                    Err(e) => format!("{branch}: {e:#}"),
                })
                .collect();
            let _ = tx.send(Event::PrOpened { job, result: Ok(format!("{}; finish the PRs in your browser", results.join(" · "))) });
        });
    }
}

/// What a workstream's folder tells an agent started there (Claude reads
/// `CLAUDE.md`, from its own folder, at the start): its slots, and each
/// repo's own instructions, imported. Rewritten only when that changes.
fn write_claude_md(dir: &Path, name: &str, links: &[(String, PathBuf)]) {
    let mut text = format!(
        "<!-- Written by velmux for the workstream \"{name}\"; rewritten as its slots change. -->\n\
         # Workstream: {name}\n\n\
         Each folder here is a slot: a git worktree of that repo, on its own branch. Make changes inside them \
         and commit in each one's own git. Bring another repo in with `velmux claim <branch> --repo <repo>`.\n"
    );
    for (link, target) in links {
        text.push_str(&format!("\n## {link}/\n"));
        if target.join("CLAUDE.md").is_file() {
            text.push_str(&format!("\n@{link}/CLAUDE.md\n"));
        }
    }
    let path = dir.join("CLAUDE.md");
    if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
        let _ = std::fs::write(path, text);
    }
}

/// Remove a workstream's folder: its links and `CLAUDE.md` (velmux's), then
/// the folder, if nothing else was put in it.
fn drop_workstream_dir(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            let _ = velmux_pool::sys::remove_link(&path);
        } else if entry.file_name() == "CLAUDE.md" && std::fs::read_to_string(&path).is_ok_and(|t| t.starts_with("<!-- Written by velmux")) {
            let _ = std::fs::remove_file(&path);
        }
    }
    let _ = std::fs::remove_dir(dir); // only if it's empty
}

/// A name velmux gives a scratch session: `scratch`, `scratch 2`, …
pub(super) fn auto_scratch_name(name: &str) -> bool {
    name == "scratch" || name.strip_prefix("scratch ").is_some_and(|k| k.parse::<u32>().is_ok())
}

/// A workstream's name from its branch, in English: `feat/saved-cards` is
/// "Saved cards" (the kind of change before a `/` dropped, words split on
/// `-`, `_` and `.`, the first capitalised).
pub(super) fn english_name(branch: &str) -> String {
    let last = branch.rsplit('/').find(|s| !s.is_empty()).unwrap_or(branch);
    let words: Vec<&str> = last.split(['-', '_', '.']).filter(|w| !w.is_empty()).collect();
    let text = words.join(" ");
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => branch.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::english_name;

    #[test]
    fn branches_become_english_names() {
        assert_eq!(english_name("feat/saved-cards"), "Saved cards");
        assert_eq!(english_name("fix/vocal-level"), "Vocal level");
        assert_eq!(english_name("vince/feat/phase_7o"), "Phase 7o");
        assert_eq!(english_name("checkout"), "Checkout");
        assert_eq!(english_name("feat/"), "Feat");
        assert_eq!(english_name("--"), "--");
    }
}
