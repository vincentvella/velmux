//! End-to-end tests (harness in `common/`).

mod common;

use std::path::Path;
use std::process::{Command, Output};
use std::time::Duration;

use common::*;

#[test]
fn base_claude_claims_a_slot_and_releases_it() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("a");
    ui.claude_id();
    // Its claim makes a workstream, with it as its Claude.
    ui.line("claim feat/e2e");
    ui.wait_for("claimed ");
    ui.wait_for("◆ E2e");
    ui.wait_for("@1");
    let slot = env.slot(&repo, "slot-1");
    assert_eq!((slot["status"].as_str(), slot["branch"].as_str()), (Some("inuse"), Some("feat/e2e")));
    ui.wait_for("│E2e · claude");
    // Released (its only slot): the workstream goes, and its Claude closes with it.
    ui.line("release");
    env.until("slot-1 to be free", || env.slot(&repo, "slot-1")["status"] == "free");
    ui.wait_gone_text("◆ E2e");
    env.until("its Claude closed", || env.json(&repo, &["panes", "--json"]).as_array().unwrap().is_empty());
}

#[test]
#[cfg(unix)]
fn a_repo_renamed_behind_a_symlink_is_claimed_where_it_is_now() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("a");
    ui.claude_id();
    // Renamed while open, with a symlink left at the old path: the project still
    // has the old base, and used to build a second pool (pools/app) through it.
    let ws = repo.parent().unwrap();
    env.run_in(ws, "mv app renamed && ln -s renamed app");
    let renamed = ws.join("renamed");
    ui.line("claim feat/moved --no-fetch --no-install");
    ui.wait_for("claimed ");
    ui.wait_for("@1 renamed");
    let slot = env.slot(&renamed, "slot-1");
    assert_eq!((slot["status"].as_str(), slot["branch"].as_str()), (Some("inuse"), Some("feat/moved")));
    // pool.lock only: the old project, still open, locks it to read status.
    let old = env.root.join("pools/app");
    let left: Vec<_> = std::fs::read_dir(&old).map(|d| d.flatten().map(|e| e.file_name()).collect()).unwrap_or_default();
    assert!(left.iter().all(|n| n == "pool.lock"), "no pool built at the old path: {left:?}");
}

#[test]
fn a_failed_install_still_claims_and_no_install_skips_it() {
    let env = Env::new();
    let repo = env.repo("app");
    // An install that always fails, noting each try.
    env.run_in(&repo, "printf 'install_cmd = \"echo try >> ../tries.log; exit 3\"\\n' > .velmux.toml && git add -A && git commit -qm cfg");
    let tries = || std::fs::read_to_string(env.root.join("pools/app/tries.log")).unwrap_or_default().lines().count();
    let ui = env.attach(&repo);
    ui.prefix("a");
    ui.claude_id();
    // From a pane, `--no-install` holds (and the slots it sets up first wait
    // for their own claims to install).
    ui.line("claim feat/a --no-fetch --no-install");
    ui.wait_for("claimed ");
    let before = tries();
    assert_eq!(before, 0, "no installs for the claim or the slots it set up");
    ui.line("release");
    env.until("slot-1 to be free", || env.slot(&repo, "slot-1")["status"] == "free");
    // (Its Claude closed with its workstream: a new one.)
    ui.prefix("a");
    ui.claude_id();
    // Without it the install runs, fails, and the slot is claimed all the same.
    ui.line("claim feat/b --no-fetch");
    let on_b = || env.json(&repo, &["status", "--json"]).as_array().unwrap().iter().find(|s| s["branch"] == "feat/b").cloned();
    env.until("a slot to be claimed for feat/b", || on_b().is_some());
    assert_eq!(tries(), before + 1);
    let slot = on_b().unwrap();
    assert_eq!(slot["status"], "inuse");
    assert!(slot["install_error"].as_str().is_some_and(|e| e.contains("exit") || e.contains("failed")), "{slot}");
    ui.wait_for("✗ install");
}

#[test]
fn a_pane_claims_one_slot_at_a_time() {
    let env = Env::new();
    let repo = env.repo("app");
    // A slow install, so the first claim is still at it.
    env.run_in(&repo, "printf 'install_cmd = \"sleep 4\"\\n' > .velmux.toml && git add -A && git commit -qm cfg");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    let pane = String::from_utf8_lossy(&env.velmux(&repo, &["debug"]).stdout).split_whitespace().nth(1).unwrap().to_string();
    let claim = |branch: &str| {
        let mut c = Command::new(VELMUX);
        c.args(["claim", branch, "--no-fetch"]).current_dir(&repo).envs(env.vars()).env("VELMUX_PANE", &pane);
        c
    };
    let mut first = claim("feat/a").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
    let on = |branch: &str| {
        let out = env.velmux(&repo, &["status", "--json"]);
        serde_json::from_slice::<serde_json::Value>(&out.stdout).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default().into_iter().any(|s| s["branch"] == branch)
    };
    // It takes its slot straight away, before installing anything.
    env.until("the first claim to take its slot", || on("feat/a"));
    let second = claim("feat/b").output().unwrap();
    let said = String::from_utf8_lossy(&second.stderr);
    assert!(!second.status.success() && said.contains("still running"), "{said}");
    assert!(first.wait().unwrap().success());
    ui.wait_for("│A · shell");
    assert!(!on("feat/b"));
}

#[test]
fn panes_says_where_every_pane_is_and_closes_one() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("a");
    let id = ui.claude_id();
    ui.line("claim feat/where --no-fetch");
    ui.wait_for("claimed ");
    ui.wait_for("│Where · claude");
    ui.prefix("|");
    ui.wait_for(PROMPT);
    // (Until its shell is up, something else may be in front of it.)
    let shell_up = || env.json(&repo, &["panes", "--json"]).as_array().unwrap().iter().any(|p| p["agent"].is_null() && p["running"] == "shell");
    env.until("the new shell to be in front in its pane", shell_up);
    let panes = env.json(&repo, &["panes", "--json"]);
    let list = panes.as_array().unwrap();
    assert_eq!(list.len(), 2, "{panes}");
    let claude = list.iter().find(|p| p["agent"] == "claude").unwrap();
    assert_eq!((claude["workstream"].as_str(), claude["session"].as_str()), (Some("Where"), Some(id.as_str())));
    assert_eq!(claude["place"], "Where");
    let shell = list.iter().find(|p| p["agent"].is_null()).unwrap();
    assert_eq!((shell["running"].as_str(), shell["focused"].as_bool(), shell["workstream"].as_str()), (Some("shell"), Some(true), Some("Where")));
    // The table marks the pane it's run from.
    let out = env.velmux(&repo, &["panes"]);
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(text.contains("Where") && text.contains("claude, "), "{text}");
    // Closing one by its number.
    let n = shell["pane"].as_u64().unwrap().to_string();
    assert!(env.velmux(&repo, &["close-pane", &n]).status.success());
    env.until("the shell to close", || env.json(&repo, &["panes", "--json"]).as_array().unwrap().len() == 1);
    let none = env.velmux(&repo, &["close-pane", "999"]);
    assert!(!none.status.success() && String::from_utf8_lossy(&none.stderr).contains("no pane 999"));
}

#[test]
fn a_program_can_report_its_own_state() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    let state = || env.json(&repo, &["panes", "--json"])[0]["state"].as_str().map(String::from);
    ui.line("reporter");
    ui.wait_for("FAKE-REPORTER");
    assert_eq!(state(), None, "nothing reported yet: a plain program");
    ui.line("title 3/5 ✓ svc#42");
    ui.line("state working");
    env.until("it to be working", || state().as_deref() == Some("working"));
    // Its title shows, as an agent's does.
    ui.wait_for("reporter — 3/5 ✓ svc#42");
    // A failure needs you.
    ui.line("state error");
    env.until("it to need you", || state().as_deref() == Some("blocked"));
    ui.line("state done");
    env.until("it to be done", || state().as_deref() == Some("idle"));
    // Back at the shell, its report goes with it.
    ui.line("state working");
    env.until("it to be working again", || state().as_deref() == Some("working"));
    ui.line("exit");
    env.until("the report to end with it", || state().is_none());
}

#[test]
fn a_slot_is_added_from_the_repos_menu_and_the_cli() {
    let env = Env::new();
    let repo = env.repo("app");
    assert!(env.velmux(&repo, &["init"]).status.success());
    let count = || env.json(&repo, &["status", "--json"]).as_array().unwrap().len();
    assert_eq!(count(), 2);
    let ui = env.attach(&repo);
    ui.click_on("app", true);
    ui.click_on("add a slot", false);
    ui.wait_for("added slot-3");
    assert_eq!(count(), 3);
    ui.wait_for("3 free");
    // And from the command line.
    assert!(env.velmux(&repo, &["add-slot"]).status.success());
    assert_eq!(count(), 4);
}

// (Windows won't delete a running program's file.)
#[cfg(unix)]
#[test]
fn a_claude_is_still_known_after_an_update_removes_its_version() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("a");
    ui.claude_id();
    let agent = || env.json(&repo, &["panes", "--json"])[0]["agent"].as_str().map(String::from);
    env.until("it to be seen as Claude", || agent().as_deref() == Some("claude"));
    // Claude's updater deletes the version that's running.
    std::fs::remove_file(env.root.join("install/claude/versions/9.9.9")).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert_eq!(agent().as_deref(), Some("claude"));
}

#[test]
fn parked_branches_that_merged_are_cleaned_up() {
    let env = Env::new();
    let repo = env.repo("app");
    env.run_in(&repo, "git remote add origin https://github.com/acme/app.git");
    assert!(env.velmux(&repo, &["init"]).status.success());
    // Two branches released with a commit each, so parked; one merges afterwards.
    for branch in ["feat/merged", "feat/open"] {
        assert!(env.velmux(&repo, &["claim", branch, "--no-fetch", "--no-install"]).status.success());
        let slot = env.json(&repo, &["status", "--json"]).as_array().unwrap().iter().find(|s| s["branch"] == branch).cloned().unwrap();
        env.run_in(Path::new(slot["path"].as_str().unwrap()), "echo x > x && git add x && git commit -qm x");
        assert!(env.velmux(&repo, &["release", slot["id"].as_str().unwrap()]).status.success());
    }
    let prs = r#"[{"headRefName":"feat/merged","number":7,"url":"https://github.com/acme/app/pull/7","state":"MERGED","isDraft":false,"statusCheckRollup":[]}]"#;
    std::fs::write(env.root.join("prs.json"), prs).unwrap();
    let ui = env.attach(&repo);
    ui.wait_for("◇ Merged");
    // The repo's menu offers to clean it up, once it knows the PR merged.
    env.until("the repo's menu to offer it", || {
        ui.click_on("app", true);
        let offered = ui.wait_for("rename space").contains("clean up merged branches…");
        if !offered {
            ui.send(b"\x1b");
        }
        offered
    });
    ui.click_on("clean up merged branches…", false);
    ui.wait_for("forget feat/merged and delete the branch?");
    ui.send(b"y");
    ui.wait_gone_text("◇ Merged");
    ui.wait_for("◇ Open");
    assert!(!env.run_in(&repo, "git branch").contains("feat/merged"));
    // And from the command line (gh says nothing of feat/open: it stays).
    assert!(env.velmux(&repo, &["gc", "--merged"]).status.success());
    assert!(env.run_in(&repo, "git branch").contains("feat/open"));
}

#[test]
fn parked_work_resumes_with_its_claude() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("a");
    let id = ui.claude_id();
    ui.line("claim feat/park");
    ui.wait_for("claimed ");
    ui.line("sh echo wip > wip.txt");
    ui.wait_for("ran true");
    ui.line("release");
    // Parked: a parked workstream, to bring back whole; its Claude closed with it.
    ui.wait_for("◇ Park");
    let parked = env.json(&repo, &["parked", "--json"]);
    assert_eq!(parked[0]["branch"], "feat/park");
    assert_eq!(parked[0]["sessions"][0], id.as_str());
    env.until("its Claude closed", || env.json(&repo, &["panes", "--json"]).as_array().unwrap().is_empty());
    // Resumed: the work, and the conversation from its transcript.
    ui.click_on("◇ Park", false);
    ui.wait_for("resume workstream");
    ui.send(b"\r");
    ui.wait_for("◆ Park");
    env.until("the stash restored", || {
        env.json(&repo, &["status", "--json"]).as_array().unwrap().iter().find(|s| s["branch"] == "feat/park").is_some_and(|s| Path::new(s["path"].as_str().unwrap()).join("wip.txt").exists())
    });
    ui.wait_for(&format!("FAKE-CLAUDE id={id} mode=resume"));
    ui.wait_for("│Park · claude");
    env.until("nothing parked", || env.json(&repo, &["parked", "--json"]).as_array().unwrap().is_empty());
}

#[test]
fn a_stopped_server_restores_scrollback() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.line(if cfg!(windows) { "1..80 | % { \"e2e-line-$_\" }" } else { "i=1; while [ $i -le 80 ]; do echo e2e-line-$i; i=$((i+1)); done" });
    ui.wait_for("e2e-line-80");
    env.stop(&repo);
    drop(ui);

    let ui = env.attach(&repo);
    ui.wait_for("app › base · ");
    ui.prefix("[");
    ui.send(b"g");
    ui.wait_for("e2e-line-1");
}

#[test]
fn a_stopped_server_brings_claude_back_as_itself() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("a");
    let id = ui.claude_id();
    env.stop(&repo);
    drop(ui);
    let ui = env.attach(&repo);
    ui.wait_for(&format!("FAKE-CLAUDE id={id} mode=resume"));
}

// (On Windows a restart can't hand the panes over: it restarts them.)
#[cfg(unix)]
#[test]
fn live_restart_keeps_panes_running() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("a");
    ui.claude_id();
    let out = env.velmux(&repo, &["restart"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("restarting"));
    std::thread::sleep(Duration::from_secs(2));
    ui.wait_for("menu");
    ui.line("say still here");
    ui.wait_for("said still here");
}

#[test]
fn find_a_conversation_and_resume_it() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("a");
    let id = ui.claude_id();
    ui.line("say the purple elephant problem");
    ui.wait_for("said the purple elephant problem");
    ui.exit_claude();

    ui.prefix("/");
    ui.wait_for("find conversation");
    ui.send(b"elephant");
    ui.wait_for("1 of 1");
    ui.wait_for("purple elephant");
    ui.send(b"\r");
    // Resumed beside the shell it left behind, so its line wraps in the split.
    let screen = ui.wait_for("mode=resume");
    assert!(screen.contains(&format!("FAKE-CLAUDE id={}", &id[..10])), "{screen}");
}

#[test]
fn a_merged_pr_offers_release_and_isnt_parked() {
    let env = Env::new();
    let repo = env.repo("app");
    env.run_in(&repo, "git remote add origin https://github.com/acme/app.git");
    assert!(env.velmux(&repo, &["init"]).status.success());
    let out = env.velmux(&repo, &["claim", "feat/pr", "--no-fetch", "--no-install"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let slot = env.slot(&repo, "slot-1");
    env.run_in(Path::new(slot["path"].as_str().unwrap()), "echo x > x && git add x && git commit -qm x");
    let prs = r#"[{"headRefName":"feat/pr","number":7,"url":"https://github.com/acme/app/pull/7","state":"MERGED","isDraft":false,
        "statusCheckRollup":[{"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"SUCCESS"}]}]"#;
    std::fs::write(env.root.join("prs.json"), prs).unwrap();

    let opened = env.root.join("opened.txt");
    let ui = env.attach(&repo);
    ui.wait_for("#7⇡ · ⏏ free");
    // Its number opens the PR.
    ui.click_on("#7⇡", false);
    env.until("the PR to open", || std::fs::read_to_string(&opened).is_ok_and(|t| t.trim() == "https://github.com/acme/app/pull/7"));
    // The slot's menu offers to release it, and so does `⏏ free` on its row.
    ui.click_on("▪ feat/pr", true);
    ui.wait_for("release (PR merged)");
    ui.send(b"\x1b");
    ui.click_on("⏏ free", false);
    ui.wait_for("y yes");
    ui.send(b"y");
    env.until("slot-1 to be free", || env.slot(&repo, "slot-1")["status"] == "free");
    assert!(env.json(&repo, &["parked", "--json"]).as_array().unwrap().is_empty(), "merged work isn't parked");
}

#[test]
fn the_claude_skill_installs_updates_and_uninstalls() {
    let env = Env::new();
    let repo = env.repo("app");
    let text = |out: Output| String::from_utf8_lossy(&out.stdout).into_owned();
    let user = env.claude_dir.join("skills/velmux/SKILL.md");
    assert!(text(env.velmux(&repo, &["skill", "install"])).contains("installed"));
    let skill = std::fs::read_to_string(&user).unwrap();
    assert!(skill.starts_with("---\nname: velmux\ndescription: "), "frontmatter first");
    assert!(skill.contains("velmux claim") && skill.contains("velmux release"));
    assert!(text(env.velmux(&repo, &["skill", "install"])).contains("already up to date"));
    std::fs::write(&user, "old").unwrap();
    assert!(text(env.velmux(&repo, &["skill", "install"])).contains("updated"));
    // Per repo, to commit.
    env.velmux(&repo, &["skill", "install", "--project"]);
    assert!(repo.join(".claude/skills/velmux/SKILL.md").exists());
    assert!(text(env.velmux(&repo, &["skill", "uninstall"])).contains("removed"));
    assert!(!user.exists());
}

#[test]
fn new_space_and_new_session_buttons() {
    let env = Env::new();
    let repo = env.repo("app");
    env.repo("other");
    let ui = env.attach(&repo);

    // ⊕ new space: repos in the scratch dir that aren't spaces yet.
    ui.click_on("new space", false);
    ui.wait_for(" new space ");
    let screen = ui.wait_for("other");
    assert!(!screen.contains("│ app"), "app is already a space:\n{screen}");
    ui.send(b"oth\r");
    ui.wait_for("added other");
    ui.wait_for("other › base");
}

#[test]
fn the_welcome_screen_sets_you_up() {
    let env = Env::new();
    env.repo("app");
    let home = env.root.join("home");
    // Nothing added yet: the welcome, with setup still to do.
    let ui = env.attach(&home);
    ui.wait_for("Welcome to velmux");
    ui.wait_for("get set up");
    ui.wait_for("teach Claude to work in velmux");
    // Single keys work: there's no pane to take them.
    ui.send(b"k");
    ui.wait_for("Claude skill installed");
    assert!(env.claude_dir.join("skills/velmux/SKILL.md").exists());
    ui.wait_gone_text("teach Claude to work in velmux");
    ui.send(b"n");
    ui.wait_for(" new space ");
    ui.send(b"app\r");
    ui.wait_for("app › base");
    // An empty repo checkout offers its own keys.
    ui.wait_for("claim a slot yourself");
    ui.send(b"a");
    ui.claude_id();
}

#[test]
fn the_guard_hook_keeps_edits_out_of_the_checkout() {
    let env = Env::new();
    let repo = env.repo("app");
    let pools = env.root.join("pools/app/slot-1");
    std::fs::create_dir_all(&pools).unwrap();
    let guard = |file: &Path| {
        let input = serde_json::json!({"tool_name": "Edit", "tool_input": {"file_path": file}, "cwd": repo}).to_string();
        let mut child = std::process::Command::new(VELMUX)
            .arg("guard")
            .envs(env.vars())
            .env("VELMUX_BASE", &repo)
            .env("VELMUX_POOL_DIR", env.root.join("pools/app"))
            .stdin(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let (code, why) = guard(&repo.join("src/new.rs"));
    assert_eq!(code, Some(2), "an edit in the checkout is blocked");
    assert!(why.contains("velmux claim"), "{why}");
    assert_eq!(guard(Path::new("README.md")).0, Some(2), "relative to cwd, too");
    assert_eq!(guard(&pools.join("README.md")).0, Some(0), "slots are fine");
    assert_eq!(guard(&env.root.join("elsewhere.txt")).0, Some(0));
}

#[test]
fn changes_in_the_checkout_are_flagged_and_move_to_a_slot() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    std::fs::write(repo.join("README.md"), "edited in the checkout\n").unwrap();
    std::fs::write(repo.join("notes.txt"), "new\n").unwrap();
    // Beside the checkout's name, not with the agents' marks on the right.
    ui.wait_for("⌂ base ✎2");
    ui.click_on("⌂ base", true);
    ui.wait_for("move changes to a slot…");
    ui.send(b"\r");
    ui.wait_for("branch for the checkout's 2 changed file(s)");
    ui.line("feat/moved");
    ui.wait_for("feat/moved*"); // dirty: the changes came along
    let slot = env.json(&repo, &["status", "--json"]).as_array().unwrap().iter().find(|s| s["branch"] == "feat/moved").cloned().unwrap();
    let path = Path::new(slot["path"].as_str().unwrap());
    assert_eq!(std::fs::read_to_string(path.join("README.md")).unwrap(), "edited in the checkout\n");
    assert!(path.join("notes.txt").exists());
    assert_eq!(env.run_in(&repo, "git status --porcelain"), "", "the checkout is clean");
    ui.wait_gone_text("✎2");
}

// (On Windows, updates come as a zip, unpacked by PowerShell.)
#[cfg(unix)]
#[test]
fn update_swaps_in_a_downloaded_binary() {
    let env = Env::new();
    let root = &env.root;
    // A "downloaded" install (outside target/, so not a dev build).
    let bin = root.join("opt/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::copy(VELMUX, bin.join("velmux")).unwrap();
    // The new release: an archive holding a stand-in binary, its checksum, and
    // the API's answer, all as local files.
    let release = root.join("release/velmux-v99.0.0-test");
    std::fs::create_dir_all(&release).unwrap();
    std::fs::write(release.join("velmux"), "#!/bin/sh\necho 'velmux 99.0.0'\n").unwrap();
    sh(&root.join("release"), "tar -czf new.tar.gz velmux-v99.0.0-test && shasum -a 256 new.tar.gz > new.tar.gz.sha256");
    let archive = format!("file://{}", root.join("release/new.tar.gz").display());
    let targets = ["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"];
    let downloads: serde_json::Map<String, serde_json::Value> = targets.iter().map(|t| (t.to_string(), archive.clone().into())).collect();
    let api = root.join("latest.json");
    std::fs::write(&api, serde_json::json!({"version": "99.0.0", "url": "https://example.com/r", "downloads": downloads}).to_string()).unwrap();

    let run = |args: &[&str]| {
        let out = Command::new(bin.join("velmux")).args(args).envs(env.vars()).env("VELMUX_UPDATE_URL", format!("file://{}", api.display())).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
    };
    let (ok, said) = run(&["update", "--check"]);
    assert!(ok && said.contains("velmux 99.0.0 is out"), "{said}");
    let (ok, said) = run(&["update"]);
    assert!(ok, "{said}");
    let (_, now) = run(&["--version"]);
    assert_eq!(now.trim(), "velmux 99.0.0", "the binary was swapped");

    // A tampered download is refused and changes nothing.
    std::fs::copy(VELMUX, bin.join("velmux")).unwrap();
    std::fs::write(root.join("release/new.tar.gz.sha256"), "0000  new.tar.gz\n").unwrap();
    let (ok, said) = run(&["update"]);
    assert!(!ok && said.contains("checksum"), "{said}");
    let (_, now) = run(&["--version"]);
    assert!(now.contains(env!("CARGO_PKG_VERSION")), "left as it was: {now}");
}

#[test]
fn a_codex_conversation_is_followed_and_resumed() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    // Pick Codex for a new conversation in the repo.
    ui.click_on("⌂ base", true);
    ui.wait_for("new conversation with…");
    let menu = ui.screen();
    let down = menu.lines().skip_while(|l| !l.contains("new conversation")).position(|l| l.contains("new conversation with…")).unwrap();
    for _ in 0..down {
        ui.send(b"j");
    }
    ui.send(b"\r");
    ui.wait_for("new conversation with…");
    ui.wait_for("Codex");
    let picker = ui.screen();
    let at = picker.lines().skip_while(|l| !l.contains("new conversation with…")).skip(1).position(|l| l.contains("Codex")).unwrap();
    for _ in 0..at {
        ui.send(b"j");
    }
    ui.send(b"\r");
    let screen = ui.wait_for("FAKE-CODEX id=");
    let id = screen.split("FAKE-CODEX id=").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
    assert!(screen.contains("mode=new"));
    // velmux finds its session from the transcript (a few seconds), saves it,
    // and brings it back as `codex resume` after a stop.
    std::thread::sleep(Duration::from_secs(5));
    env.stop(&repo);
    drop(ui);
    let ui = env.attach(&repo);
    ui.wait_for(&format!("FAKE-CODEX id={id} mode=resume"));
}

#[test]
fn an_agent_with_a_session_hook_is_resumed() {
    let env = Env::new();
    let repo = env.repo("app");
    // Droid is set up: `skill install` gives it velmux's session hook.
    let factory = env.root.join("home/.factory");
    std::fs::create_dir_all(&factory).unwrap();
    std::fs::write(factory.join("settings.json"), r#"{"model":"mine"}"#).unwrap();
    let out = env.velmux(&repo, &["skill", "install"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("session hook for Droid"), "{}", String::from_utf8_lossy(&out.stdout));
    let settings = std::fs::read_to_string(factory.join("settings.json")).unwrap();
    assert!(settings.contains("agent-hook droid") && settings.contains("\"model\": \"mine\""), "{settings}");
    // Started by hand in a shell, its hook tells velmux the session…
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.line("droid");
    let screen = ui.wait_for("FAKE-DROID id=");
    let id = screen.split("FAKE-DROID id=").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
    std::thread::sleep(Duration::from_secs(2));
    // …so after a stop it comes back as `droid --resume <id>`.
    env.stop(&repo);
    drop(ui);
    let ui = env.attach(&repo);
    ui.wait_for(&format!("FAKE-DROID id={id} mode=resume"));
    // Its permission menu shows as blocked (herdr's rules for Droid).
    ui.line("ask");
    ui.wait_for("Enter to select");
    env.until("the sidebar to show it blocked", || ui.find("▲").is_some());
    // And uninstalling takes the hook out again, leaving your settings.
    env.velmux(&repo, &["skill", "uninstall"]);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(factory.join("settings.json")).unwrap()).unwrap(), serde_json::json!({"model":"mine"}));
}

#[test]
fn the_sidebar_resizes_by_its_edge_and_keys_and_keeps_its_width() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    // The column of the sidebar's edge, on the second row.
    let edge = |ui: &common::Ui| ui.screen().lines().nth(1).and_then(|l| l.chars().position(|c| c == '│')).unwrap();
    let start = edge(&ui);
    // Press on the edge, drag it 10 columns right, let go (SGR mouse, 1-based).
    let row = 5;
    ui.send(format!("\x1b[<0;{};{row}M", start + 1).as_bytes());
    ui.send(format!("\x1b[<32;{};{row}M", start + 6).as_bytes());
    ui.send(format!("\x1b[<32;{};{row}M", start + 11).as_bytes());
    ui.send(format!("\x1b[<0;{};{row}m", start + 11).as_bytes());
    env.until("the edge to follow the drag", || edge(&ui) == start + 10);
    // The keys move it 4 at a time, and repeat without the prefix.
    ui.prefix("<");
    env.until("the sidebar to narrow", || edge(&ui) == start + 6);
    ui.prefix(">");
    ui.send(b">");
    env.until("a repeated > without the prefix", || edge(&ui) == start + 14);
    // It won't go narrower than 20 columns.
    ui.prefix("<");
    ui.send(b"<<<<<<<<");
    env.until("the sidebar to stop at its minimum", || edge(&ui) == 20);
    // A key after the repeat window goes to the pane again.
    std::thread::sleep(Duration::from_secs(1));
    ui.send(b">");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(edge(&ui), 20);
    ui.prefix(">");
    ui.prefix(">");
    env.until("the sidebar to widen", || edge(&ui) == 28);
    // It stays that wide after a restart.
    env.stop(&repo);
    drop(ui);
    let ui = env.attach(&repo);
    env.until("the width to come back", || edge(&ui) == 28);
}

#[test]
fn a_slots_conversations_are_named_after_it_unless_you_named_them() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("a");
    let id = ui.claude_id();
    ui.line("say hello");
    let transcript = || {
        std::fs::read_dir(env.claude_dir.join("projects")).unwrap().flatten().map(|d| d.path().join(format!("{id}.jsonl"))).find(|p| p.is_file()).unwrap()
    };
    let title = || velmux_pool::claude::custom_title(&transcript());
    // In the checkout: the repo, then with Claude's own title once it has one.
    env.until("a checkout conversation to be named after its repo", || title().as_deref() == Some("app"));
    ui.line("aititle Plan the login flow");
    ui.wait_for("titled ");
    env.until("Claude's title to join it", || title().as_deref() == Some("app · Plan the login flow"));
    ui.line("claim feat/names");
    ui.wait_for("@1");
    // Its claim makes a workstream, named after the conversation (Claude's own
    // title for it); the conversation is named after the workstream.
    ui.wait_for("◆ Plan the login flow");
    env.until("the conversation to be named after its workstream", || title().as_deref() == Some("Plan the login flow"));
    // Renaming the workstream renames it too.
    ui.prefix("W");
    ui.wait_for("name");
    ui.line("checkout");
    env.until("the conversation to follow the workstream's name", || title().as_deref() == Some("checkout"));
    // Once you've named it yourself (/rename), velmux leaves it alone.
    velmux_pool::claude::set_title(&transcript(), &id, "my own name").unwrap();
    ui.prefix("W");
    ui.wait_for("name");
    ui.send(&[0x15]); // clear the field
    ui.line("payments");
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(title().as_deref(), Some("my own name"));
}

#[test]
fn a_claude_from_a_slot_is_its_workstreams_one() {
    let env = Env::new();
    let repo = env.repo("app");
    assert!(env.velmux(&repo, &["init"]).status.success());
    assert!(env.velmux(&repo, &["claim", "feat/x", "--no-fetch", "--no-install"]).status.success());
    let ui = env.attach(&repo);
    // A slot claimed on its own is a workstream of its own.
    ui.click_on("feat/x", false);
    ui.wait_for("│X");
    ui.send(b"a");
    ui.wait_for("FAKE-CLAUDE id=");
    ui.wait_for("│X · claude");
    // There's one: asking again shows it.
    ui.prefix("a");
    ui.wait_for("a workstream has one Claude");
    assert_eq!(env.json(&repo, &["panes", "--json"]).as_array().unwrap().len(), 1);
}

#[test]
fn next_and_previous_place_follow_the_sidebar() {
    let env = Env::new();
    let repo = env.repo("app");
    assert!(env.velmux(&repo, &["init"]).status.success());
    for b in ["feat/a", "feat/b"] {
        assert!(env.velmux(&repo, &["claim", b, "--no-fetch", "--no-install"]).status.success());
    }
    let ui = env.attach(&repo);
    ui.wait_for("◆ B");
    // ⌘⌃] (as Ghostty sends it) steps through every place listed, panes or
    // not: each workstream (not its slots again), then each checkout.
    let next = || ui.send(b"\x1b[93;13u");
    for want in ["│A", "│B", "app › base"] {
        next();
        ui.wait_for(want);
    }
    ui.send(b"\x1b[91;13u");
    ui.wait_for("│B");
}

#[test]
fn a_workstream_groups_slots_from_several_repos() {
    let env = Env::new();
    let app = env.repo("app");
    let api = env.repo("api");
    for repo in [&app, &api] {
        assert!(env.velmux(repo, &["init"]).status.success());
    }
    assert!(env.velmux(&app, &["claim", "feat/a", "--no-fetch", "--no-install"]).status.success());
    let ui = env.attach(&app);
    // A slot claimed on its own has a workstream of its own; move it into a new one.
    ui.wait_for("◆ A");
    move_slot(&ui, "feat/a", Some("checkout"));
    ui.wait_for("@1 app");
    ui.wait_gone_text("◆ A");
    // Its folder has a random name (not the workstream's) beside the pools.
    let dir = env.ws_dir(&app, "checkout");
    assert_eq!(dir.parent(), Some(env.root.join("pools/.persistent").as_path()));
    assert!(dir.file_name().unwrap().to_string_lossy().starts_with("ws-"), "{}", dir.display());
    let app_slot = env.slot(&app, "slot-1")["path"].as_str().unwrap().to_string();
    env.until("the folder to link the app's slot", || velmux_pool::sys::read_link(&dir.join("app")).is_ok_and(|t| t.to_string_lossy() == app_slot));
    env.until("its CLAUDE.md to list the slot", || std::fs::read_to_string(dir.join("CLAUDE.md")).is_ok_and(|t| t.contains("## app/")));
    // Its one Claude started with it; it claims a slot in another repo into it.
    ui.claude_id();
    // (Forward slashes: `sh` would eat a Windows path's backslashes.)
    ui.line(&format!("sh velmux claim feat/b --repo {} --no-fetch", api.display().to_string().replace('\\', "/")));
    ui.wait_for("into the workstream checkout");
    ui.wait_for("@1 api");
    assert_eq!(env.slot(&api, "slot-1")["status"], "inuse");
    env.until("the folder to link the api's slot too", || velmux_pool::sys::read_link(&dir.join("api")).is_ok());
    // `velmux workstream`: from anywhere by name (JSON for scripts)…
    env.until("velmux workstream to list both slots", || {
        let w = env.json(&app, &["workstream", "checkout", "--json"]);
        let slots = w["slots"].as_array().cloned().unwrap_or_default();
        let has = |repo: &str, branch: &str| slots.iter().any(|s| s["repo"] == repo && s["branch"] == branch);
        w["name"] == "checkout" && has("app", "feat/a") && has("api", "feat/b")
    });
    // …and, inside it, the one you're in.
    ui.line("sh velmux workstream");
    ui.wait_for("checkout  (");
    // Another Claude here is the same one: a workstream has one.
    ui.prefix("a");
    ui.wait_for("a workstream has one Claude");
    // A shell working in one of its slots: a split in its one tab.
    ui.click_on("▪ feat/a", true);
    ui.click_on("shell here", false);
    ui.wait_for(PROMPT);
    ui.line("echo still-here");
    ui.wait_for("still-here");
    let panes = env.json(&app, &["panes", "--json"]);
    assert_eq!(panes.as_array().unwrap().len(), 2);
    assert!(panes.as_array().unwrap().iter().all(|p| p["workstream"] == "checkout"), "{panes}");
    // Releasing it hands every slot back and removes it…
    ui.click_on("◆ checkout", true);
    ui.click_on("release workstream…", false);
    ui.wait_for("y yes");
    ui.send(b"y");
    env.until("both slots to be free", || env.slot(&app, "slot-1")["status"] == "free" && env.slot(&api, "slot-1")["status"] == "free");
    ui.wait_gone_text("◆ checkout");
    // …its panes (the shell, and its Claude) close with it…
    env.until("its panes closed", || env.json(&app, &["panes", "--json"]).as_array().unwrap().is_empty());
    // …and its folder is emptied of links (kept while it may be resumed).
    env.until("no links left", || std::fs::read_dir(&dir).into_iter().flatten().flatten().all(|e| e.file_name() == "CLAUDE.md"));
}

#[test]
fn slots_drag_into_a_workstream_and_out_to_their_own() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    for b in ["feat/drag", "feat/two"] {
        assert!(env.velmux(&app, &["claim", b, "--no-fetch", "--no-install"]).status.success());
    }
    let ui = env.attach(&app);
    ui.wait_for("◆ Two");
    // `+` on the heading starts an empty one, with its Claude.
    let (_, y) = ui.find("WORKSTREAMS").unwrap();
    let plus = ui.screen().lines().nth(y as usize).unwrap().chars().take(32).collect::<String>().rfind('+').unwrap();
    ui.send(format!("\x1b[<0;{};{}M\x1b[<0;{};{}m", plus + 1, y + 1, plus + 1, y + 1).as_bytes());
    ui.wait_for("name for the workstream");
    ui.line("dragged");
    ui.wait_for("◆ dragged");
    let id = ui.claude_id();
    // Drag both slots onto it (SGR: press, move, release); their own workstreams go.
    for b in ["feat/drag", "feat/two"] {
        let (sx, sy) = ui.find(&format!("▪ {b}")).unwrap();
        let (_, wy) = ui.find("◆ dragged").unwrap();
        ui.send(format!("\x1b[<0;{};{}M", sx + 2, sy + 1).as_bytes());
        ui.send(format!("\x1b[<32;{};{}M", sx + 2, sy).as_bytes());
        ui.send(format!("\x1b[<32;{};{}M", sx + 2, wy + 1).as_bytes());
        ui.send(format!("\x1b[<0;{};{}m", sx + 2, wy + 1).as_bytes());
        ui.wait_gone_text(&format!("◆ {b}"));
    }
    ui.wait_for("@2 app");
    // It's all still there after the server stops and starts again.
    env.stop(&app);
    drop(ui);
    let ui = env.attach(&app);
    ui.wait_for("◆ dragged");
    ui.wait_for("@2 app");
    // Its menu takes one out again, into a workstream of its own.
    ui.click_on("▪ feat/drag", true);
    click_anywhere(&ui, "move to its own workstream");
    ui.wait_for("◆ Drag");
    // Its Claude is named after it.
    ui.click_on("◆ dragged", false);
    ui.wait_for(&format!("FAKE-CLAUDE id={id}"));
    ui.line("say hi");
    env.until("its conversation to be named after the workstream", || {
        std::fs::read_dir(env.claude_dir.join("projects"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|d| d.path().join(format!("{id}.jsonl")))
            .find(|p| p.is_file())
            .and_then(|t| velmux_pool::claude::custom_title(&t))
            .as_deref()
            == Some("dragged")
    });
}

#[test]
fn a_slots_claude_is_parked_while_it_is_in_a_workstream() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    let ui = env.attach(&app);
    ui.prefix("a");
    let id = ui.claude_id();
    ui.line("claim feat/own");
    ui.wait_for("│Own · claude");
    let with_it = || env.json(&app, &["panes", "--json"]).as_array().unwrap().iter().find(|p| p["session"].as_str().is_some_and(|s| s.contains(&id))).map(|p| p["workstream"].clone());
    // Another workstream, with a second slot (its Claude claims it).
    let (_, y) = ui.find("WORKSTREAMS").unwrap();
    let plus = ui.screen().lines().nth(y as usize).unwrap().chars().take(32).collect::<String>().rfind('+').unwrap();
    ui.send(format!("\x1b[<0;{};{}M\x1b[<0;{};{}m", plus + 1, y + 1, plus + 1, y + 1).as_bytes());
    ui.wait_for("name for the workstream");
    ui.line("solo");
    ui.wait_for("◆ solo");
    ui.wait_for("│solo · claude");
    // (It has no slots yet: it names the repo. Forward slashes for `sh`.)
    ui.line(&format!("sh velmux claim feat/two --repo {} --no-fetch", app.display().to_string().replace('\\', "/")));
    ui.wait_for("@1 app");
    // feat/own joins it: it has one Claude (its own), so feat/own's is parked…
    move_slot(&ui, "feat/own", None);
    ui.wait_gone_text("◆ Own");
    env.until("feat/own's Claude to close", || with_it().is_none());
    ui.wait_for("@2 app");
    // …and comes back when it leaves, into a workstream of its own again.
    ui.click_on("▪ feat/own", true);
    click_anywhere(&ui, "move to its own workstream");
    ui.wait_for("◆ Own");
    env.until("feat/own's Claude to resume there", || with_it() == Some(serde_json::json!("Own")));
}

#[test]
fn a_claude_claiming_in_another_repo_is_released_with_its_workstream() {
    let env = Env::new();
    let app = env.repo("app");
    let api = env.repo("api");
    for repo in [&app, &api] {
        assert!(env.velmux(repo, &["init"]).status.success());
    }
    let ui = env.attach(&app);
    ui.prefix("a");
    let id = ui.claude_id();
    // From app's checkout, a slot in api: a workstream, with the conversation as its Claude.
    ui.line(&format!("claim feat/x --repo {}", api.display()));
    ui.wait_for("claimed ");
    ui.wait_for("│X · claude");
    ui.wait_for("@1 api");
    assert_eq!(env.slot(&api, "slot-1")["status"], "inuse");
    assert_eq!(env.slot(&app, "slot-1")["status"], "free", "nothing claimed in app");
    assert!(ui.screen().contains(&format!("FAKE-CLAUDE id={id}")), "the same conversation, moved");
    // Released: api's slot is handed back and the conversation closes (not
    // into either checkout).
    ui.line("release");
    env.until("api's slot to be free", || env.slot(&api, "slot-1")["status"] == "free");
    env.until("its Claude closed", || env.json(&app, &["panes", "--json"]).as_array().unwrap().is_empty());
}

#[test]
fn releasing_a_workstream_closes_its_panes() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    assert!(env.velmux(&app, &["claim", "feat/menu", "--no-fetch", "--no-install"]).status.success());
    let ui = env.attach(&app);
    ui.click_on("feat/menu", false);
    ui.wait_for("│Menu");
    ui.send(b"c");
    ui.wait_for(PROMPT);
    ui.line("echo still-here");
    ui.wait_for("still-here");
    // Its menu's release: it says its panes close, and they do.
    ui.click_on("◆ Menu", true);
    ui.click_on("release workstream…", false);
    ui.wait_for("its panes close");
    ui.send(b"y");
    env.until("the slot to be free", || env.slot(&app, "slot-1")["status"] == "free");
    ui.wait_gone_text("◆ Menu");
    env.until("its shell closed", || env.json(&app, &["panes", "--json"]).as_array().unwrap().is_empty());
}

#[test]
fn releasing_from_a_pane_in_one_of_several_slots_releases_that_one() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    let ui = env.attach(&app);
    ui.prefix("a");
    ui.claude_id();
    ui.line("claim feat/w");
    ui.wait_for("│W · claude");
    ui.line("sh velmux claim feat/w2 --no-fetch");
    ui.wait_for("@2 app");
    let dir = env.ws_dir(&app, "W");
    env.until("both links", || velmux_pool::sys::read_link(&dir.join("app-1")).is_ok() && velmux_pool::sys::read_link(&dir.join("app-2")).is_ok());
    // A shell in slot-1 releases it: just that slot leaves; the workstream stays.
    ui.click_on("@1 app", true);
    ui.click_on("shell here", false);
    // (Its shell, up and focused, before typing into it.)
    env.until("a shell beside the Claude", || env.json(&app, &["panes", "--json"]).as_array().unwrap().len() == 2);
    ui.wait_for(PROMPT);
    ui.line("velmux release");
    env.until("slot-1 to be free", || env.slot(&app, "slot-1")["status"] == "free");
    assert_eq!(env.slot(&app, "slot-2")["status"], "inuse");
    ui.wait_gone_text("@1 app");
    ui.wait_for("◆ W");
    env.until("its link to go", || velmux_pool::sys::read_link(&dir.join("app")).is_ok());
}

#[test]
fn releasing_a_workstreams_only_slot_releases_the_workstream() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    assert!(env.velmux(&app, &["claim", "feat/menu", "--no-fetch", "--no-install"]).status.success());
    let ui = env.attach(&app);
    ui.click_on("feat/menu", false);
    ui.wait_for("│Menu");
    // Its only slot: releasing it releases the workstream.
    ui.click_on("▪ feat/menu", true);
    ui.click_on("release slot", false);
    ui.wait_for("release Menu and its 1 slot");
    ui.send(b"y");
    env.until("the slot to be free", || env.slot(&app, "slot-1")["status"] == "free");
    ui.wait_gone_text("◆ Menu");
}

#[test]
fn a_workstream_claims_a_slot_in_a_repo_from_its_screen() {
    let env = Env::new();
    let app = env.repo("app");
    let api = env.repo("api");
    for repo in [&app, &api] {
        assert!(env.velmux(repo, &["init"]).status.success());
    }
    // Both repos open in velmux (attaching in a repo adds it).
    drop(env.attach(&api));
    let ui = env.attach(&app);
    ui.wait_for("api");
    let (_, y) = ui.find("WORKSTREAMS").unwrap();
    let plus = ui.screen().lines().nth(y as usize).unwrap().chars().take(32).collect::<String>().rfind('+').unwrap();
    ui.send(format!("\x1b[<0;{};{}M\x1b[<0;{};{}m", plus + 1, y + 1, plus + 1, y + 1).as_bytes());
    ui.wait_for("name for the workstream");
    ui.line("pair");
    ui.claude_id();
    // Its menu: pick the repo, then name the branch.
    ui.click_on("◆ pair", true);
    ui.click_on("claim a slot in a repo", false);
    ui.wait_for("a slot in…");
    let menu = ui.screen();
    let at = menu.lines().skip_while(|l| !l.contains("a slot in…")).skip(1).position(|l| l.contains(" api")).unwrap();
    for _ in 0..at {
        ui.send(b"j");
    }
    ui.send(b"\r");
    ui.wait_for("branch for a slot in api");
    ui.line("feat/pair");
    env.until("api's slot to be claimed", || env.slot(&api, "slot-1")["status"] == "inuse");
    ui.wait_for("@1 api");
    assert_eq!(env.slot(&api, "slot-1")["branch"], "feat/pair");
    assert_eq!(env.slot(&app, "slot-1")["status"], "free");
    env.until("its link", || velmux_pool::sys::read_link(&env.ws_dir(&app, "pair").join("api")).is_ok());
}

// (A POSIX shell prints the line.)
#[cfg(unix)]
#[test]
fn a_pane_gets_its_text_back_when_a_split_closes() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    let long = format!("{}END", "x".repeat(70));
    ui.line("printf 'x%.0s' $(seq 70); echo END");
    ui.wait_for(&long);
    // A split narrows the pane: the line wraps…
    ui.prefix("|");
    env.until("the line to wrap", || !ui.screen().contains(&long));
    // …and closing it gives the whole line back (vt100 alone cut it off for good).
    ui.line("exit");
    ui.wait_for(&long);
}

#[test]
fn a_panes_right_click_menu_splits_zooms_and_closes_it() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    let right_click = |x: u16, y: u16| ui.send(format!("\x1b[<2;{x};{y}M\x1b[<2;{x};{y}m").as_bytes());
    let count = |needle: &str| ui.screen().matches(needle).count();
    // Right-click in the pane: its menu; the first item splits it.
    right_click(70, 12);
    ui.wait_for("split right");
    ui.wait_for("close pane");
    ui.send(b"\r");
    // Split panes get a title bar each.
    let titles = || ui.screen().lines().nth(1).map_or(0, |l| l.matches("   shell").count());
    env.until("two panes, each with a title", || titles() == 2);
    // Now it can zoom (and unzoom) from the menu too.
    right_click(110, 12);
    ui.wait_for("zoom");
    let menu = ui.screen();
    let at = menu.lines().skip_while(|l| !l.contains("split right")).position(|l| l.contains(" zoom")).unwrap();
    for _ in 0..at {
        ui.send(b"j");
    }
    ui.send(b"\r");
    env.until("one pane shown, zoomed", || titles() <= 1);
    right_click(70, 12);
    ui.wait_for("unzoom");
    // And close it: back to one pane.
    let menu = ui.screen();
    let at = menu.lines().skip_while(|l| !l.contains("split right")).position(|l| l.contains("close pane")).unwrap();
    for _ in 0..at {
        ui.send(b"j");
    }
    ui.send(b"\r");
    env.until("one pane left", || {
        let s = ui.screen();
        titles() == 0 && !s.contains("close pane") && count(PROMPT) >= 1
    });
}

// (Windows' ConPTY keeps a program's mouse reporting to itself, so velmux
// can't see it there.)
#[cfg(unix)]
#[test]
fn an_agent_that_takes_the_mouse_still_gets_the_pane_menu() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("a");
    ui.claude_id();
    // Claude Code turns mouse reporting on: a right-click is still velmux's menu.
    ui.line("mouse");
    ui.line("say ready");
    ui.wait_for("said ready");
    let debug = || String::from_utf8_lossy(&env.velmux(&repo, &["debug"]).stdout).into_owned();
    let start = std::time::Instant::now();
    while !debug().contains("mouse ButtonMotion") {
        assert!(start.elapsed() < WAIT, "the pane never reported mouse mode: {}", debug());
        std::thread::sleep(Duration::from_millis(100));
    }
    ui.send(b"\x1b[<2;80;12M\x1b[<2;80;12m");
    ui.wait_for("split right");
}

#[test]
fn dragging_a_selection_to_a_panes_edge_scrolls_both_ways() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    // (PowerShell echoes `1..400` itself: wait for what follows the numbers.)
    let (list, done) = if cfg!(windows) { ("1..400; 'list' + 'ed'", "listed") } else { ("seq 1 400", "400") };
    ui.line(list);
    ui.wait_for(done);
    // Scroll well back into history with the wheel (SGR 64 = wheel up).
    for _ in 0..40 {
        ui.send(b"\x1b[<64;80;10M");
    }
    // The number on the pane's first row (just under its title).
    let top = |ui: &Ui| {
        let s = ui.screen();
        s.lines().nth(1).and_then(|l| l.split('│').nth(1)).and_then(|t| t.split_whitespace().next()?.parse::<u32>().ok()).unwrap_or(0)
    };
    env.until("the view to be back in history", || (1..300).contains(&top(&ui)));
    let before = top(&ui);
    // Drag from the middle onto the pane's last row (the screen's foot) and hold.
    ui.send(b"\x1b[<0;80;10M");
    ui.send(b"\x1b[<32;80;20M");
    ui.send(format!("\x1b[<32;80;{ROWS}M").as_bytes());
    env.until("the view to scroll down by itself", || top(&ui) > before + 20);
    // Held above the top edge, it scrolls back up the same way.
    let lower = top(&ui);
    ui.send(b"\x1b[<32;80;1M");
    env.until("the view to scroll up by itself", || top(&ui) + 20 < lower);
    ui.send(b"\x1b[<0;80;1m");
}

#[test]
fn a_workstream_sums_up_its_prs_and_opens_them() {
    let env = Env::new();
    let app = env.repo("app");
    let api = env.repo("api");
    for (repo, name) in [(&app, "app"), (&api, "api")] {
        env.run_in(repo, &format!("git remote add origin https://github.com/acme/{name}.git"));
        assert!(env.velmux(repo, &["init"]).status.success());
    }
    assert!(env.velmux(&app, &["claim", "feat/a", "--no-fetch", "--no-install"]).status.success());
    assert!(env.velmux(&api, &["claim", "feat/b", "--no-fetch", "--no-install"]).status.success());
    let prs = r#"[
      {"headRefName":"feat/a","number":11,"url":"https://github.com/acme/app/pull/11","state":"OPEN","isDraft":false,
       "statusCheckRollup":[{"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"FAILURE"}]},
      {"headRefName":"feat/b","number":22,"url":"https://github.com/acme/api/pull/22","state":"OPEN","isDraft":false,
       "statusCheckRollup":[{"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"SUCCESS"}]}
    ]"#;
    std::fs::write(env.root.join("prs.json"), prs).unwrap();
    drop(env.attach(&api));
    let ui = env.attach(&app);
    ui.wait_for("#11✗");
    ui.wait_for("#22✓");
    // Both slots into one workstream.
    move_slot(&ui, "feat/a", Some("pair"));
    move_slot(&ui, "feat/b", None);
    ui.wait_for("@1 api");
    // Its row sums them up: two PRs, one failing.
    ui.wait_for("2 PR ✗1");
    // And opens them all.
    ui.click_on("◆ pair", true);
    ui.click_on("open all PRs", false);
    let opened = env.root.join("opened.txt");
    env.until("both PRs to open", || {
        let t = std::fs::read_to_string(&opened).unwrap_or_default();
        t.contains("acme/app/pull/11") && t.contains("acme/api/pull/22")
    });
    // Both merge: it's done, says so, and `⏏ release` on its row hands it all back.
    std::fs::write(env.root.join("prs.json"), prs.replace("\"OPEN\"", "\"MERGED\"")).unwrap();
    ui.wait_for("all 2 PRs merged");
    ui.wait_for("⏏ release");
    ui.click_on("⏏ release", false);
    ui.wait_for("y yes");
    ui.send(b"y");
    env.until("both slots to be free", || env.slot(&app, "slot-1")["status"] == "free" && env.slot(&api, "slot-1")["status"] == "free");
}

#[test]
fn a_conversation_to_the_right_starts_beside_the_pane() {
    let env = Env::new();
    let repo = env.repo("app");
    assert!(env.velmux(&repo, &["init"]).status.success());
    assert!(env.velmux(&repo, &["claim", "feat/side", "--no-fetch", "--no-install"]).status.success());
    let ui = env.attach(&repo);
    ui.click_on("feat/side", false);
    ui.wait_for("│Side");
    ui.send(b"c");
    ui.wait_for(PROMPT);
    ui.send(b"\x1b[<2;70;12M\x1b[<2;70;12m");
    ui.wait_for("conversation to the right");
    let menu = ui.screen();
    let at = menu.lines().skip_while(|l| !l.contains("split right")).position(|l| l.contains("conversation to the right")).unwrap();
    for _ in 0..at {
        ui.send(b"j");
    }
    ui.send(b"\r");
    // The workstream's Claude, beside the shell, in the workstream (not the checkout).
    ui.wait_for("FAKE-CLAUDE id=");
    let panes = env.json(&repo, &["panes", "--json"]);
    assert_eq!(panes.as_array().unwrap().len(), 2);
    assert!(panes.as_array().unwrap().iter().all(|p| p["workstream"] == "Side"), "{panes}");
}

#[test]
fn a_released_workstream_comes_back_whole() {
    let env = Env::new();
    let app = env.repo("app");
    let api = env.repo("api");
    for repo in [&app, &api] {
        assert!(env.velmux(repo, &["init"]).status.success());
    }
    for (repo, branch) in [(&app, "feat/a"), (&api, "feat/b")] {
        assert!(env.velmux(repo, &["claim", branch, "--no-fetch", "--no-install"]).status.success());
        let slot = env.slot(repo, "slot-1");
        env.run_in(Path::new(slot["path"].as_str().unwrap()), "echo wip > wip.txt");
    }
    drop(env.attach(&api));
    let ui = env.attach(&app);
    ui.wait_for("◆ B");
    move_slot(&ui, "feat/a", Some("pair"));
    move_slot(&ui, "feat/b", None);
    ui.wait_for("@1 api");
    let dir = env.ws_dir(&app, "pair");
    ui.click_on("◆ pair", false);
    let id = ui.claude_id();
    ui.exit_claude(); // (closed: resumed from its transcript, below)
    // Released half-way: both branches park, and it's kept as one.
    ui.click_on("◆ pair", true);
    ui.click_on("release workstream…", false);
    ui.wait_for("y yes");
    ui.send(b"y");
    env.until("both slots free", || env.slot(&app, "slot-1")["status"] == "free" && env.slot(&api, "slot-1")["status"] == "free");
    ui.wait_for("◇ pair");
    ui.wait_for("2 branches");
    assert!(ui.find("◇ A").is_none(), "its branches are listed with it, not on their own:\n{}", ui.screen());
    // Still there after the server stops and starts again.
    env.stop(&app);
    drop(ui);
    let ui = env.attach(&app);
    ui.wait_for("◇ pair");
    // Resume it: a workstream again, both branches claimed back with their work.
    ui.click_on("◇ pair", false);
    ui.wait_for("resume workstream");
    ui.send(b"\r");
    ui.wait_for("◆ pair");
    // (In whichever slot each claim took.)
    let slot_on = |repo: &Path, branch: &str| {
        env.json(repo, &["status", "--json"]).as_array().unwrap().iter().find(|s| s["branch"] == branch && s["status"] == "inuse").cloned()
    };
    // (A slot shows as claimed a moment before its parked work is back in it.)
    for (repo, branch) in [(&app, "feat/a"), (&api, "feat/b")] {
        env.until("its uncommitted work to come back", || slot_on(repo, branch).is_some_and(|s| Path::new(s["path"].as_str().unwrap()).join("wip.txt").exists()));
    }
    ui.wait_gone_text("◇ pair");
    // In the folder it had, its Claude resumed: the same conversation.
    assert_eq!(env.ws_dir(&app, "pair"), dir);
    env.until("its links back", || velmux_pool::sys::read_link(&dir.join("api")).is_ok());
    // (Asked of velmux, not clicked: the sidebar is still settling as its slots come back.)
    env.until("its Claude resumed in it", || {
        env.json(&app, &["panes", "--json"]).as_array().unwrap().iter().any(|p| p["workstream"] == "pair" && p["session"].as_str().is_some_and(|s| s.contains(&id)))
    });
}

#[test]
fn prefix_space_opens_the_menu_for_whats_focused() {
    let env = Env::new();
    let repo = env.repo("app");
    assert!(env.velmux(&repo, &["init"]).status.success());
    assert!(env.velmux(&repo, &["claim", "feat/keys", "--no-fetch", "--no-install"]).status.success());
    let ui = env.attach(&repo);
    ui.click_on("feat/keys", false);
    ui.wait_for("│Keys");
    // An empty place: its own menu. (Waiting for items the keys popup, up
    // between the prefix and the key, doesn't list.)
    ui.prefix(" ");
    ui.wait_for("copy path");
    ui.send(b"\x1b");
    ui.wait_gone_text("copy path");
    // A pane: the pane's menu, whose last item is its place's.
    ui.send(b"c");
    ui.wait_for(PROMPT);
    ui.prefix(" ");
    ui.wait_for("conversation to the right");
    let menu = ui.screen();
    let at = menu.lines().skip_while(|l| !l.contains("split right")).position(|l| l.contains("Keys…")).unwrap_or_else(|| panic!("no Keys… in the menu:\n{menu}"));
    for _ in 0..at {
        ui.send(b"j");
    }
    ui.send(b"\r");
    ui.wait_for("copy path");
}

#[test]
fn a_workstream_syncs_all_its_slots() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    assert!(env.velmux(&app, &["claim", "feat/s", "--no-fetch", "--no-install"]).status.success());
    let ui = env.attach(&app);
    ui.wait_for("◆ S");
    // main moves on: the slot falls behind…
    env.run_in(&app, "echo more > more.txt && git add -A && git commit -qm more");
    ui.wait_for("↓1");
    // …and the workstream's menu brings every slot up to date.
    ui.click_on("◆ S", true);
    ui.click_on("sync all slots", false);
    env.until("the slot to be up to date", || env.slot(&app, "slot-1")["behind"] == 0);
    ui.wait_gone_text("↓1");
}

#[test]
fn a_workstream_pushes_its_branches_for_prs() {
    let env = Env::new();
    let app = env.repo("app");
    let api = env.repo("api");
    for (repo, name) in [(&app, "app"), (&api, "api")] {
        let bare = env.root.join(format!("remotes/{name}.git"));
        env.run_in(repo, &format!("git clone -q --bare . '{0}' && git remote add origin '{0}' && git fetch -q origin", bare.display()));
        assert!(env.velmux(repo, &["init"]).status.success());
    }
    for (repo, branch) in [(&app, "feat/p"), (&api, "feat/q")] {
        assert!(env.velmux(repo, &["claim", branch, "--no-fetch", "--no-install"]).status.success());
        let slot = env.slot(repo, "slot-1");
        env.run_in(Path::new(slot["path"].as_str().unwrap()), "echo x > x && git add x && git commit -qm x");
    }
    drop(env.attach(&api));
    let ui = env.attach(&app);
    ui.wait_for("◆ Q");
    move_slot(&ui, "feat/p", Some("both"));
    move_slot(&ui, "feat/q", None);
    ui.wait_for("@1 api");
    // One action pushes every slot without a PR and opens one for each.
    ui.click_on("◆ both", true);
    ui.click_on("push & open PRs", false);
    let pushed = |name: &str, branch: &str| {
        let out = Command::new("git").args(["ls-remote", "--heads"]).arg(env.root.join(format!("remotes/{name}.git"))).arg(branch).output().unwrap();
        !out.stdout.is_empty()
    };
    env.until("both branches pushed", || pushed("app", "feat/p") && pushed("api", "feat/q"));
    ui.wait_for("finish the PRs in your browser");
}

#[test]
fn old_parked_work_is_flagged_and_discarded_from_the_repos_menu() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    assert!(env.velmux(&app, &["claim", "feat/stale", "--no-fetch", "--no-install"]).status.success());
    let slot = env.slot(&app, "slot-1");
    env.run_in(Path::new(slot["path"].as_str().unwrap()), "echo wip > wip.txt");
    assert!(env.velmux(&app, &["release", "slot-1"]).status.success());
    // Parked 40 days ago.
    let state = env.root.join("pools/app/pool.json");
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&state).unwrap()).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    v["parked"][0]["parked_at"] = serde_json::json!(now - 40 * 86400);
    std::fs::write(&state, v.to_string()).unwrap();
    let ui = env.attach(&app);
    ui.wait_for("◇ Stale");
    ui.wait_for("40d");
    // The repo's menu offers to clear it out.
    ui.click_on("app", true);
    ui.click_on("discard parked work older", false);
    ui.wait_for("y yes");
    ui.send(b"y");
    ui.wait_gone_text("◇ Stale");
    assert!(env.json(&app, &["parked", "--json"]).as_array().unwrap().is_empty());
}

#[test]
fn the_agents_view_puts_what_needs_you_first_then_groups_the_rest() {
    let env = Env::new();
    let app = env.repo("app");
    let api = env.repo("api");
    drop(env.attach(&api));
    let ui = env.attach(&app);
    // A Claude in each repo's checkout.
    ui.prefix("a");
    ui.claude_id();
    ui.click_on("api", false);
    ui.wait_for("api › base");
    ui.send(b"a");
    ui.claude_id();
    ui.line("usage 84000");
    ui.wait_for("used 84000");
    ui.prefix("g");
    ui.wait_for("APP");
    ui.wait_for("API");
    assert!(!ui.screen().contains("NEEDS YOU"));
    // How full each Claude's context is.
    ui.wait_for("84k context");
    // api's asks for permission: it moves up, under NEEDS YOU, saying for how long.
    let ask = env.root.join("ask.ans");
    std::fs::write(&ask, "Bash command\n  rm -rf dist\nDo you want to proceed?\n❯ 1. Yes\n  2. No\nEsc to cancel\n").unwrap();
    ui.line(&format!("show {}", ask.display()));
    ui.wait_for("NEEDS YOU");
    ui.wait_for("blocked");
    let (needs, apps) = (ui.find("NEEDS YOU").unwrap().1, ui.find("APP").unwrap().1);
    let api_row = ui.find("api › base").unwrap().1;
    assert!(needs < api_row && api_row < apps, "the blocked one first:\n{}", ui.screen());
}

#[test]
fn focus_follows_the_mouse_when_turned_on() {
    let env = Env::new();
    let repo = env.repo("app");
    let config = env.root.join("config.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, format!("focus_follows_mouse = true\n{text}")).unwrap();
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.prefix("|"); // split right; the new right pane has focus
    std::thread::sleep(Duration::from_secs(1));
    let focused = || {
        let out = env.velmux(&repo, &["debug"]);
        String::from_utf8_lossy(&out.stdout).split_whitespace().nth(1).unwrap_or_default().to_string()
    };
    let right = focused();
    // Move (no button) over the left pane: SGR code 35.
    ui.send(b"\x1b[<35;40;10M");
    env.until("focus to follow the pointer left", || focused() != right);
    let left = focused();
    ui.send(b"\x1b[<35;110;10M");
    env.until("focus to follow it back right", || focused() == right);
    assert_ne!(left, right);
}

#[test]
fn tabs_open_switch_and_rename() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.line("echo first-tab");
    ui.wait_for("first-tab");
    // A new tab: a shell of its own.
    ui.prefix("t");
    env.until("the new tab", || !ui.screen().contains("first-tab"));
    ui.wait_for(PROMPT);
    ui.line("echo second-tab");
    ui.wait_for("second-tab");
    // Next (wrapping round), back to the last one, and previous.
    ui.prefix("\t");
    ui.wait_for("first-tab");
    ui.prefix(";");
    ui.wait_for("second-tab");
    ui.prefix("\x1b[Z");
    ui.wait_for("first-tab");
    // Named, it shows in the tab bar.
    ui.prefix("T");
    ui.wait_for("rename tab 1");
    ui.line("logs");
    ui.wait_for("logs");
}

#[test]
fn panes_move_focus_and_resize_by_keys() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.prefix("|");
    let debug = || String::from_utf8_lossy(&env.velmux(&repo, &["debug"]).stdout).into_owned();
    let focused = || debug().split_whitespace().nth(1).unwrap_or_default().to_string();
    let width = || debug().split(" · ").find_map(|p| p.strip_prefix("parser ")).and_then(|s| s.split('x').next()).and_then(|w| w.parse::<u16>().ok()).unwrap_or(0);
    env.until("the split", || env.json(&repo, &["panes", "--json"]).as_array().unwrap().len() == 2);
    let right = focused();
    // Arrows move focus between them; j and k cycle.
    ui.prefix("\x1b[D");
    env.until("focus to move left", || focused() != right);
    let left = focused();
    ui.prefix("\x1b[C");
    env.until("focus back right", || focused() == right);
    ui.prefix("j");
    env.until("j to cycle", || focused() == left);
    ui.prefix("k");
    env.until("k to cycle back", || focused() == right);
    // H and L move the divider: the focused (right) pane narrows, then widens.
    let before = width();
    ui.prefix("H");
    env.until("the right pane to widen", || width() > before);
    ui.prefix("L");
    ui.prefix("L");
    env.until("and narrow", || width() < before);
}

#[test]
fn the_location_picker_goes_to_a_slot() {
    let env = Env::new();
    let repo = env.repo("app");
    assert!(env.velmux(&repo, &["init"]).status.success());
    assert!(env.velmux(&repo, &["claim", "feat/pick", "--no-fetch", "--no-install"]).status.success());
    let ui = env.attach(&repo);
    ui.wait_for("feat/pick");
    ui.prefix("w");
    ui.send(b"pick");
    ui.send(b"\r");
    ui.wait_for("│Pick");
    // Escape leaves it without going anywhere.
    ui.prefix("w");
    ui.send(b"zzz");
    ui.send(b"\x1b");
    std::thread::sleep(Duration::from_millis(300));
    assert!(ui.screen().contains("│Pick"), "{}", ui.screen());
}

#[test]
fn config_reloads_from_the_file_and_says_what_is_wrong() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    let config = env.root.join("config.toml");
    let text = std::fs::read_to_string(&config).unwrap_or_default();
    // A new prefix applies without a restart…
    std::fs::write(&config, text.replace("prefix = \"C-a\"", "prefix = \"C-g\"")).unwrap();
    ui.prefix("R");
    ui.wait_for("config reloaded · prefix");
    ui.send(b"\x07c");
    ui.wait_for(PROMPT);
    // …and a broken file keeps the old settings.
    std::fs::write(&config, "prefix = [\n").unwrap();
    ui.send(b"\x07R");
    // (The sidebar's width of it: "config error, kept the old settings: …".)
    env.until("the config error", || ui.screen().contains("config error") || ui.screen().contains("reload failed"));
}

#[test]
fn the_theme_and_sound_pickers_save_what_you_pick() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    let config = env.root.join("config.toml");
    ui.prefix("\x14"); // ctrl+t
    ui.send(b"j");
    ui.send(b"\r");
    ui.wait_for("theme: ");
    env.until("the theme saved", || std::fs::read_to_string(&config).is_ok_and(|t| t.contains("theme = ")));
    // Sounds: kept as they are (moving would play them).
    ui.prefix("m");
    ui.click_on("sounds…", false);
    ui.wait_for("blocked on you");
    ui.send(b"\r");
    ui.wait_for("sounds: ");
    env.until("the sounds saved", || std::fs::read_to_string(&config).is_ok_and(|t| t.contains("done_sound")));
}

// (A POSIX shell script stands in for the editor.)
#[cfg(unix)]
#[test]
fn scrollback_and_settings_open_in_your_editor() {
    let env = Env::new();
    let repo = env.repo("app");
    let opened = env.root.join("edited.txt");
    let editor = env.root.join("editor.sh");
    std::fs::write(&editor, format!("#!/bin/sh\ncat \"$1\" >> '{}'\necho EDITED\n", opened.display())).unwrap();
    env.run_in(&env.root, &format!("chmod +x '{}'", editor.display()));
    let config = env.root.join("config.toml");
    let text = std::fs::read_to_string(&config).unwrap_or_default();
    std::fs::write(&config, format!("editor = \"{}\"\n{text}", editor.display())).unwrap();
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.line("echo in-the-history");
    ui.wait_for("in-the-history");
    // The pane's history, as text, in the editor (in a tab of its own).
    ui.prefix("]");
    env.until("the history in the editor", || std::fs::read_to_string(&opened).is_ok_and(|t| t.contains("in-the-history")));
    // Settings: the config file, in the editor; closing it reloads.
    ui.prefix("s");
    env.until("the config in the editor", || std::fs::read_to_string(&opened).is_ok_and(|t| t.contains("editor = ")));
    ui.wait_for("config reloaded");
}

#[test]
fn attention_jumps_to_what_needs_you() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("o");
    ui.wait_for("nothing needs you right now");
    ui.prefix("c");
    ui.wait_for(PROMPT);
    // A program that reports it needs you, then focus moves away from it.
    ui.line("reporter");
    ui.wait_for("FAKE-REPORTER");
    ui.line("state error");
    let pane = env.json(&repo, &["panes", "--json"])[0]["pane"].clone();
    ui.prefix("|");
    let focused = || env.json(&repo, &["panes", "--json"]).as_array().unwrap().iter().find(|p| p["focused"] == true).map(|p| p["pane"].clone());
    env.until("the split to have focus", || focused().is_some_and(|f| f != pane));
    ui.prefix("o");
    env.until("attention to jump to it", || focused() == Some(pane.clone()));
}

#[test]
fn a_herdr_session_is_imported_into_the_running_server() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.wait_for("app");
    let session = serde_json::json!({
        "version": 3,
        "workspaces": [{
            "custom_name": "App", "identity_cwd": repo, "active_tab": 0,
            "tabs": [{
                "layout": {"Split": {"direction": "Horizontal", "ratio": 0.5, "first": {"Pane": 1}, "second": {"Pane": 2}}},
                "panes": {"1": {"cwd": repo}, "2": {"cwd": repo}},
                "zoomed": false
            }]
        }]
    });
    let file = env.root.join("herdr.json");
    std::fs::write(&file, session.to_string()).unwrap();
    let out = env.velmux(&repo, &["import-herdr", "--file", file.to_str().unwrap()]);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{text}");
    env.until("its two panes", || env.json(&repo, &["panes", "--json"]).as_array().unwrap().len() == 2);
    // Again: velmux already has panes there, so it's skipped.
    let out = env.velmux(&repo, &["import-herdr", "--file", file.to_str().unwrap()]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("already has panes there"), "{}", String::from_utf8_lossy(&out.stdout));
}

#[test]
fn number_keys_jump_between_a_repos_places() {
    let env = Env::new();
    let repo = env.repo("app");
    assert!(env.velmux(&repo, &["init"]).status.success());
    assert!(env.velmux(&repo, &["claim", "feat/one", "--no-fetch", "--no-install"]).status.success());
    let ui = env.attach(&repo);
    ui.wait_for("feat/one");
    // 1: the first slot; 0: back to the checkout.
    ui.prefix("1");
    ui.wait_for("│One");
    ui.wait_for("no panes");
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.prefix("0");
    ui.wait_for("app › base");
    // A free slot, or one there isn't, just says so.
    ui.prefix("2");
    ui.wait_for("slot-2 is free");
    ui.prefix("9");
    ui.wait_for("no slot-9");
    // alt+N: the Nth place with panes open, across repos.
    ui.prefix("\x1b1");
    ui.wait_for("│One · shell");
    ui.prefix("\x1b9");
    ui.wait_for("no location 9");
}

#[test]
fn splits_down_move_focus_vertically_and_resize() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.prefix("-");
    let debug = || String::from_utf8_lossy(&env.velmux(&repo, &["debug"]).stdout).into_owned();
    let focused = || debug().split_whitespace().nth(1).unwrap_or_default().to_string();
    let height = || debug().split(" · ").find_map(|p| p.strip_prefix("parser ")).and_then(|s| s.split('x').nth(1)).and_then(|h| h.parse::<u16>().ok()).unwrap_or(0);
    env.until("the split", || env.json(&repo, &["panes", "--json"]).as_array().unwrap().len() == 2);
    let bottom = focused();
    ui.prefix("\x1b[A");
    env.until("focus to move up", || focused() != bottom);
    ui.prefix("\x1b[B");
    env.until("focus back down", || focused() == bottom);
    // K and J move the divider: the bottom pane grows, then shrinks.
    let before = height();
    ui.prefix("K");
    env.until("the bottom pane to grow", || height() > before);
    ui.prefix("J");
    ui.prefix("J");
    env.until("and shrink", || height() < before);
}

#[test]
fn the_sidebar_hides_and_help_redraw_and_detach_work() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.wait_for("POOL");
    ui.prefix("b");
    ui.wait_gone_text("POOL");
    ui.prefix("b");
    ui.wait_for("POOL");
    // Help: every key after the prefix, until a key closes it.
    ui.prefix("?");
    ui.wait_for("split right");
    ui.send(b"\x1b");
    ui.wait_gone_text("split right");
    ui.prefix("\x0c"); // ctrl+l
    ui.wait_for("POOL");
    // Detach: the client leaves, the server (and its panes) stay.
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.prefix("d");
    ui.wait_for("detached");
    env.until("its pane still there", || env.json(&repo, &["panes", "--json"]).as_array().unwrap().len() == 1);
    let ui = env.attach(&repo);
    ui.wait_for("app › base · shell");
}

// (`cat -v` shows the byte it got.)
#[cfg(unix)]
#[test]
fn the_prefix_twice_reaches_the_program() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.line("cat -v");
    ui.prefix("\x01");
    ui.send(b"\r");
    ui.wait_for("^A");
}

#[test]
fn quitting_asks_first() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.prefix("Q");
    ui.wait_for("stop the server?");
    ui.send(b"n");
    ui.wait_gone_text("stop the server?");
    assert!(env.velmux(&repo, &["panes", "--json"]).status.success(), "still running");
    ui.prefix("Q");
    ui.wait_for("stop the server?");
    ui.send(b"y");
    env.until("the server to stop", || !env.velmux(&repo, &["panes", "--json"]).status.success());
}

// (On Windows a restart can't hand the panes over: it restarts them.)
#[cfg(unix)]
#[test]
fn restarting_from_the_keys_keeps_the_panes() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.line("echo before-restart");
    ui.wait_for("before-restart");
    let pane = env.json(&repo, &["panes", "--json"])[0]["pane"].clone();
    ui.prefix("\x12"); // ctrl+r
    ui.wait_for("restarted");
    assert_eq!(env.json(&repo, &["panes", "--json"])[0]["pane"], pane, "the same pane, still running");
    ui.line("echo after-restart");
    ui.wait_for("after-restart");
}

#[test]
fn a_scratch_session_opens_from_the_keys() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    // A sidebar row by its name alone (scratch sessions have no glyph; their
    // agents' states sit at its right edge).
    let row = |name: &str| ui.screen().lines().position(|l| l.chars().take(26).collect::<String>().trim_matches(|c| c == ' ' || c == '▌') == name);
    // A scratch session: a workstream not promoted yet, with its Claude,
    // listed (and looking) like any scratch session…
    ui.prefix("S");
    ui.claude_id();
    ui.wait_for("│scratch · claude");
    env.until("it under SCRATCH", || row("scratch") > row("SCRATCH"));
    // …until its Claude claims a slot (to write code): then it's a workstream,
    // for good, with the change's name.
    // (Forward slashes: `sh` would eat a Windows path's backslashes.)
    ui.line(&format!("sh velmux claim feat/real --repo {} --no-fetch", repo.display().to_string().replace('\\', "/")));
    ui.wait_for("@1 app");
    ui.wait_for("◆ Real");
    env.until("it to move up among the workstreams", || ui.find("◆ Real").map(|(_, y)| y as usize) < row("POOL"));
    // The next one can be called scratch again; then scratch 2.
    ui.prefix("S");
    env.until("a new scratch", || row("scratch").is_some());
    ui.prefix("S");
    env.until("scratch 2", || row("scratch 2").is_some());
}

#[test]
fn a_slots_pr_opens_its_checks_copies_its_link_and_sends_failures_to_claude() {
    let env = Env::new();
    let app = env.repo("app");
    env.run_in(&app, "git remote add origin https://github.com/acme/app.git");
    assert!(env.velmux(&app, &["init"]).status.success());
    let prs = r#"[{"headRefName":"feat/a","number":11,"url":"https://github.com/acme/app/pull/11","state":"OPEN","isDraft":false,
      "statusCheckRollup":[{"__typename":"CheckRun","name":"lint","status":"COMPLETED","conclusion":"FAILURE"}]}]"#;
    std::fs::write(env.root.join("prs.json"), prs).unwrap();
    let ui = env.attach(&app);
    // Away from a slot there's no PR to open.
    ui.prefix("P");
    ui.wait_for("focus a slot");
    // A Claude claims the slot (and works there).
    ui.prefix("a");
    ui.claude_id();
    ui.line("claim feat/a --no-fetch --no-install");
    ui.wait_for("#11✗");
    let opened = env.root.join("opened.txt");
    let opened_has = |s: &str| std::fs::read_to_string(&opened).unwrap_or_default().contains(s);
    let menu = |item: &str| {
        ui.click_on("▪ feat/a", true);
        ui.click_on(item, false);
    };
    menu("open checks");
    env.until("its checks to open", || opened_has("acme/app/pull/11/checks"));
    menu("copy PR link");
    ui.wait_for("PR link copied");
    menu("open in browser");
    env.until("its port to open", || opened_has("http://localhost:"));
    // The failures go to the slot's Claude, as a prompt.
    menu("send failures to Claude");
    ui.wait_for("CI failed on PR #11 (lint)");
    // P: the PR itself.
    ui.prefix("P");
    env.until("the PR to open", || opened_has("acme/app/pull/11\n"));
}

#[test]
fn a_branch_without_a_pr_is_pushed_for_one() {
    let env = Env::new();
    let app = env.repo("app");
    let bare = env.root.join("remotes/app.git");
    env.run_in(&app, &format!("git clone -q --bare . '{0}' && git remote add origin '{0}' && git fetch -q origin", bare.display()));
    assert!(env.velmux(&app, &["init"]).status.success());
    assert!(env.velmux(&app, &["claim", "feat/n", "--no-fetch", "--no-install"]).status.success());
    let slot = env.slot(&app, "slot-1");
    env.run_in(Path::new(slot["path"].as_str().unwrap()), "echo n > n && git add n && git commit -qm n");
    let ui = env.attach(&app);
    ui.click_on("◆ N", false);
    ui.wait_for("│N");
    ui.prefix("P");
    ui.wait_for("pushed feat/n");
    let out = Command::new("git").args(["ls-remote", "--heads"]).arg(&bare).arg("feat/n").output().unwrap();
    assert!(!out.stdout.is_empty(), "the branch is on the remote");
}

#[test]
fn velmux_move_puts_a_pane_where_you_say() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    assert!(env.velmux(&app, &["claim", "feat/m", "--no-fetch", "--no-install"]).status.success());
    let slot_path = env.slot(&app, "slot-1")["path"].as_str().unwrap().to_string();
    let ui = env.attach(&app);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    let place = || env.json(&app, &["panes", "--json"])[0]["place"].as_str().unwrap_or_default().to_string();
    // A branch a slot has, the repo, repo/slot, a path in a slot, the repo's path
    // (a slot shows as its workstream, M).
    for (to, want) in [("feat/m", "M"), ("app", "base"), ("app/slot-1", "M"), ("app", "base"), (slot_path.as_str(), "M"), (app.to_str().unwrap(), "base")] {
        ui.line(&format!("velmux move '{to}'"));
        env.until(&format!("the pane to move to {want} (velmux move {to})"), || place().contains(want));
    }
    ui.line("velmux move nowhere");
    ui.wait_for("no place \"nowhere\"");
    // Claiming a branch a slot already has: the pane goes there.
    ui.line("velmux claim feat/m --no-fetch");
    env.until("the pane in feat/m's workstream", || place() == "M");
    assert_eq!(env.slot(&app, "slot-2")["status"], "free", "no second slot for it");
}

#[test]
fn a_slot_syncs_from_its_keys_and_all_slots_from_the_repos_menu() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    for branch in ["feat/x", "feat/y"] {
        assert!(env.velmux(&app, &["claim", branch, "--no-fetch", "--no-install"]).status.success());
    }
    let ui = env.attach(&app);
    ui.prefix("u");
    ui.wait_for("focus a slot");
    env.run_in(&app, "echo more > more.txt && git add -A && git commit -qm more");
    env.until("both slots behind", || env.slot(&app, "slot-1")["behind"] == 1 && env.slot(&app, "slot-2")["behind"] == 1);
    // u in a slot syncs that one…
    ui.click_on("◆ X", false);
    ui.wait_for("│X");
    ui.prefix("u");
    env.until("slot-1 synced", || env.slot(&app, "slot-1")["behind"] == 0);
    assert_eq!(env.slot(&app, "slot-2")["behind"], 1, "only that one");
    // …and the repo's menu syncs every slot that's behind.
    env.run_in(&app, "echo again > again.txt && git add -A && git commit -qm again");
    env.until("both behind again", || env.slot(&app, "slot-1")["behind"] == 1 && env.slot(&app, "slot-2")["behind"] == 2);
    // (Both, as velmux sees them: it syncs the ones it knows are behind.)
    ui.wait_for("@1 app · ↓1");
    ui.wait_for("@2 app · ↓2");
    // The repo's row: just under REPOS.
    let (_, y) = ui.find("POOL").unwrap();
    click_at(&ui, 2, 3, y + 2);
    ui.click_on("sync all slots", false);
    let synced = || env.slot(&app, "slot-1")["behind"] == 0 && env.slot(&app, "slot-2")["behind"] == 0;
    let start = std::time::Instant::now();
    while !synced() {
        // (Says how they stand, and what velmux said, if it never happens.)
        assert!(start.elapsed() < common::WAIT, "both slots never synced: {} / {}\n{}", env.slot(&app, "slot-1"), env.slot(&app, "slot-2"), ui.screen());
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_fetch_that_fast_forwards_the_checkout_says_which_slots_fell_behind() {
    let env = Env::new();
    let app = env.repo("app");
    let bare = env.root.join("remotes/app.git");
    env.run_in(&app, &format!("git clone -q --bare . '{0}' && git remote add origin '{0}' && git fetch -q origin && git branch -q -u origin/main", bare.display()));
    let config = env.root.join("config.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text.replace("fetch_every = 0", "fetch_every = 1")).unwrap();
    assert!(env.velmux(&app, &["init"]).status.success());
    assert!(env.velmux(&app, &["claim", "feat/f", "--no-fetch", "--no-install"]).status.success());
    // Someone else pushes to main.
    let other = env.root.join("other");
    env.run_in(&env.root, &format!("git clone -q '{}' '{}'", bare.display(), other.display()));
    env.run_in(&other, "git -c user.name=o -c user.email=o@o commit -q --allow-empty -m theirs && git push -q origin HEAD:main");
    // The first fetch, when velmux starts, brings the checkout up to date.
    let ui = env.attach(&app);
    ui.wait_for("fast-forwarded 1 commit");
    env.until("the checkout to have it", || env.run_in(&app, "git log -1 --format=%s").trim() == "theirs");
    ui.wait_for("slot-1 is behind");
}

/// SGR mouse: press and release of `button` at (x, y), 1-based.
fn click_at(ui: &Ui, button: u8, x: u16, y: u16) {
    ui.send(format!("\x1b[<{button};{x};{y}M\x1b[<{button};{x};{y}m").as_bytes());
}

/// Where `needle` first shows anywhere on screen (0-based col, row);
/// `Ui::find` only looks in the sidebar.
fn find_anywhere(ui: &Ui, needle: &str) -> (u16, u16) {
    ui.wait_for(needle);
    ui.screen().lines().enumerate().find_map(|(r, l)| l.find(needle).map(|i| (l[..i].chars().count() as u16, r as u16))).unwrap()
}

/// A left click on `needle`, wherever it is on screen.
fn click_anywhere(ui: &Ui, needle: &str) {
    let (x, y) = find_anywhere(ui, needle);
    click_at(ui, 0, x + 2, y + 1);
}

#[test]
fn the_tab_bar_switches_opens_and_scrolls_tabs() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.line("echo first-tab");
    ui.prefix("t");
    ui.wait_for("2 shell");
    let tabs = || env.json(&repo, &["panes", "--json"]).as_array().unwrap().len();
    // Its `+` opens another.
    let (x, y) = find_anywhere(&ui, "2 shell  +");
    click_at(&ui, 0, x + "2 shell  +".len() as u16, y + 1);
    env.until("a third tab", || tabs() == 3);
    ui.wait_for("3 shell");
    // A click on one goes there; the wheel steps through them.
    click_anywhere(&ui, "1 shell");
    ui.wait_for("first-tab");
    let (x, y) = find_anywhere(&ui, "1 shell");
    ui.send(format!("\x1b[<65;{};{}M", x + 2, y + 1).as_bytes());
    env.until("the wheel to step to tab 2", || !ui.screen().contains("first-tab"));
    ui.send(format!("\x1b[<64;{};{}M", x + 2, y + 1).as_bytes());
    ui.wait_for("first-tab");
}

#[test]
fn the_empty_screens_items_are_clickable() {
    let env = Env::new();
    let repo = env.repo("app");
    assert!(env.velmux(&repo, &["init"]).status.success());
    let ui = env.attach(&repo);
    click_anywhere(&ui, "claim a slot yourself");
    ui.wait_for("branch for new slot");
    ui.send(b"\x1b");
    click_anywhere(&ui, "new Claude conversation");
    ui.claude_id();
}

#[test]
fn clicks_focus_panes_and_dragging_the_divider_resizes_them() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.prefix("|");
    let debug = || String::from_utf8_lossy(&env.velmux(&repo, &["debug"]).stdout).into_owned();
    let focused = || debug().split_whitespace().nth(1).unwrap_or_default().to_string();
    let width = || debug().split(" · ").find_map(|p| p.strip_prefix("parser ")).and_then(|s| s.split('x').next()).and_then(|w| w.parse::<u16>().ok()).unwrap_or(0);
    env.until("the split", || env.json(&repo, &["panes", "--json"]).as_array().unwrap().len() == 2);
    // The divider: the second `│` on a pane row (the first is the sidebar's).
    let row = ui.screen().lines().nth(10).unwrap().to_string();
    let divider = row.chars().enumerate().filter(|(_, c)| *c == '│').map(|(i, _)| i as u16).nth(1).unwrap();
    let right = focused();
    // A click in the left pane focuses it; one on the right pane's title bar, that one.
    click_at(&ui, 0, divider - 10, 12);
    env.until("the left pane focused", || focused() != right);
    click_at(&ui, 0, divider + 10, 2);
    env.until("the right pane focused", || focused() == right);
    // Drag the divider left: the right pane widens.
    let before = width();
    ui.send(format!("\x1b[<0;{};12M", divider + 1).as_bytes());
    ui.send(format!("\x1b[<32;{};12M", divider - 9).as_bytes());
    ui.send(format!("\x1b[<0;{};12m", divider - 9).as_bytes());
    env.until("the right pane to widen", || width() > before + 5);
}

#[test]
fn double_and_triple_clicks_copy_a_word_and_a_line() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    // (Quoted: PowerShell's echo puts each argument on its own line.)
    ui.line("echo 'alpha-word beta'");
    // (The output line, not the command echoing it.)
    env.until("the output", || ui.screen().lines().any(|l| l.trim_end().ends_with("│alpha-word beta")));
    // Its first letter: just right of the sidebar's border.
    let (x, y) = ui.screen().lines().enumerate().find_map(|(y, l)| l.trim_end().ends_with("│alpha-word beta").then(|| (l.chars().position(|c| c == '│').unwrap() as u16 + 1, y as u16))).unwrap();
    let press = |n: usize| {
        let mut bytes = String::new();
        for _ in 0..n {
            bytes.push_str(&format!("\x1b[<0;{};{}M\x1b[<0;{};{}m", x + 2, y + 1, x + 2, y + 1));
        }
        ui.send(bytes.as_bytes());
    };
    press(2);
    ui.wait_for("copied to clipboard");
    ui.wait_gone_text("copied to clipboard");
    press(3);
    ui.wait_for("copied to clipboard");
}

// (A POSIX shell's `printf` and `cat -v` play the full-screen program.)
#[cfg(unix)]
#[test]
fn programs_get_clicks_when_they_take_the_mouse_and_arrows_for_the_wheel() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    // On the alternate screen without the mouse, the wheel scrolls it with arrow keys.
    ui.line("printf '\\033[?1049h'; cat -v");
    std::thread::sleep(Duration::from_millis(400));
    ui.send(b"\x1b[<64;70;12M");
    ui.wait_for("^[[A^[[A^[[A");
    ui.send(b"\x03");
    // A program that takes the mouse gets the click itself.
    ui.line("printf '\\033[?1049l\\033[?1000h\\033[?1006h'; cat -v");
    std::thread::sleep(Duration::from_millis(400));
    click_at(&ui, 0, 70, 12);
    ui.wait_for("^[[<0;");
    ui.send(b"\x03");
}

#[test]
fn the_sidebar_reorders_repos_by_drag_and_lists_agents() {
    let env = Env::new();
    let app = env.repo("app");
    let api = env.repo("api");
    drop(env.attach(&api));
    let ui = env.attach(&app);
    ui.wait_for(" api");
    // A repo's row: its name (its free slots, or "no slots", sit at the right).
    let row = |name: &str| ui.screen().lines().position(|l| l.chars().take(12).collect::<String>().trim_end() == format!(" {name}")).unwrap_or(usize::MAX);
    let (first, second) = if row("app") < row("api") { ("app", "api") } else { ("api", "app") };
    // Drag the second repo above the first.
    let (x, from) = (3u16, row(second) as u16 + 1);
    let to = row(first) as u16 + 1;
    ui.send(format!("\x1b[<0;{x};{from}M").as_bytes());
    ui.send(format!("\x1b[<32;{x};{}M", from - 1).as_bytes());
    ui.send(format!("\x1b[<32;{x};{to}M").as_bytes());
    ui.send(format!("\x1b[<0;{x};{to}m").as_bytes());
    env.until("the repos to swap", || row(second) < row(first));
    // The agents view lists conversations; a click on one goes to it.
    ui.prefix("a");
    ui.claude_id();
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.click_on("agents", false);
    ui.wait_for("idle");
    let focused = || env.json(&app, &["panes", "--json"]).as_array().unwrap().iter().find(|p| p["focused"] == true).and_then(|p| p["agent"].as_str().map(String::from));
    assert_eq!(focused(), None, "the shell has focus");
    ui.click_on("app › base", false);
    env.until("the Claude focused", || focused().as_deref() == Some("claude"));
    ui.click_on("spaces", false);
    ui.wait_for("POOL");
}

#[test]
fn a_slot_dragged_onto_the_repos_gets_a_workstream_of_its_own() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    for b in ["feat/back", "feat/stay"] {
        assert!(env.velmux(&app, &["claim", b, "--no-fetch", "--no-install"]).status.success());
    }
    let ui = env.attach(&app);
    ui.wait_for("◆ Stay");
    move_slot(&ui, "feat/back", Some("ws"));
    move_slot(&ui, "feat/stay", None);
    ui.wait_for("@2 app");
    let (sx, sy) = ui.find("▪ feat/back").unwrap();
    let (_, ry) = ui.find("POOL").unwrap();
    ui.send(format!("\x1b[<0;{};{}M", sx + 2, sy + 1).as_bytes());
    ui.send(format!("\x1b[<32;{};{}M", sx + 2, sy + 2).as_bytes());
    ui.send(format!("\x1b[<32;{};{}M", sx + 2, ry + 1).as_bytes());
    ui.send(format!("\x1b[<0;{};{}m", sx + 2, ry + 1).as_bytes());
    ui.wait_for("◆ Back");
    ui.wait_for("◆ ws");
    let members = |ws: &str| env.json(&app, &["workstream", ws, "--json"])["slots"].as_array().map_or(0, |s| s.len());
    env.until("one slot in each", || members("ws") == 1 && members("Back") == 1);
}

/// Move a slot into a workstream from its menu: a new one called `name`, or
/// (`None`) the first other one listed.
fn move_slot(ui: &Ui, branch: &str, name: Option<&str>) {
    ui.click_on(&format!("▪ {branch}"), true);
    ui.click_on("move to workstream…", false);
    match name {
        Some(name) => {
            ui.click_on("new workstream…", false);
            ui.wait_for("name for the workstream");
            ui.line(name);
            ui.wait_for(&format!("◆ {name}"));
        }
        None => {
            ui.wait_for("new workstream…");
            ui.send(b"\r");
        }
    }
}

#[test]
fn a_workstream_has_one_tab() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    ui.prefix("S");
    ui.claude_id();
    // A new tab there says so.
    ui.prefix("t");
    ui.wait_for("a workstream has one tab");
    assert_eq!(env.json(&repo, &["panes", "--json"]).as_array().unwrap().len(), 1);
    // The checkout keeps its tabs. (Its repo, opened in the pool, shows it.)
    let (_, y) = ui.find("POOL").unwrap();
    click_at(&ui, 0, 3, y + 2);
    ui.click_on("⌂ base", false);
    ui.prefix("c");
    ui.wait_for(PROMPT);
    ui.prefix("t");
    ui.wait_for("2 shell");
}

#[test]
fn a_parked_workstreams_changes_can_be_discarded() {
    let env = Env::new();
    let repo = env.repo("app");
    assert!(env.velmux(&repo, &["init"]).status.success());
    assert!(env.velmux(&repo, &["claim", "feat/drop", "--no-fetch", "--no-install"]).status.success());
    let slot = env.slot(&repo, "slot-1");
    env.run_in(Path::new(slot["path"].as_str().unwrap()), "echo wip > wip.txt");
    let ui = env.attach(&repo);
    ui.click_on("◆ Drop", true);
    ui.click_on("release workstream…", false);
    ui.wait_for("y yes");
    ui.send(b"y");
    ui.wait_for("◇ Drop");
    ui.click_on("◇ Drop", true);
    click_anywhere(&ui, "discard its parked changes…");
    ui.wait_for("its branches are kept");
    ui.send(b"y");
    ui.wait_gone_text("◇ Drop");
    env.until("nothing parked", || env.json(&repo, &["parked", "--json"]).as_array().unwrap().is_empty());
}

#[test]
fn a_scratch_session_is_made_a_workstream_from_its_menu() {
    let env = Env::new();
    let repo = env.repo("app");
    let ui = env.attach(&repo);
    let row = |name: &str| ui.screen().lines().position(|l| l.chars().take(26).collect::<String>().trim_matches(|c| c == ' ' || c == '▌') == name);
    ui.prefix("S");
    ui.claude_id();
    env.until("it under SCRATCH", || row("scratch") > row("SCRATCH"));
    let y = row("scratch").unwrap() as u16;
    click_at(&ui, 2, 5, y + 1);
    click_anywhere(&ui, "make it a workstream…");
    ui.wait_for("name for the workstream");
    ui.line("Plans");
    // A workstream now (slots or not), up among them.
    ui.wait_for("◆ Plans");
    env.until("it among the workstreams", || ui.find("◆ Plans").map(|(_, y)| y as usize) < row("POOL"));
    assert!(row("SCRATCH").is_some_and(|s| ui.screen().lines().skip(s + 1).take(2).all(|l| !l.contains("Plans"))));
}

#[test]
fn a_workstream_keeps_its_released_branch_to_resume() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    assert!(env.velmux(&app, &["claim", "feat/keep", "--no-fetch", "--no-install"]).status.success());
    let slot = env.slot(&app, "slot-1");
    let path = slot["path"].as_str().unwrap().to_string();
    env.run_in(Path::new(&path), "echo wip > wip.txt");
    let ui = env.attach(&app);
    ui.wait_for("◆ Keep");
    // Its slot released from inside it (no pane: a plain terminal)…
    assert!(env.velmux(Path::new(&path), &["release"]).status.success());
    env.until("the slot free", || env.slot(&app, "slot-1")["status"] == "free");
    // …it stays a workstream, with the branch parked under it (not a parked
    // workstream of its own, nor a scratch session).
    ui.wait_for("▫ feat/keep");
    ui.wait_for("◆ Keep");
    let (_, ws) = ui.find("◆ Keep").unwrap();
    let (_, repos) = ui.find("POOL").unwrap();
    assert!(ws < repos, "{}", ui.screen());
    assert!(ui.find("◇ Keep").is_none(), "{}", ui.screen());
    // Resumed, it comes back into that workstream, with its work.
    ui.click_on("▫ feat/keep", false);
    ui.wait_for("parked · feat/keep");
    ui.send(b"\r");
    // (In whichever slot the claim took.)
    env.until("its work back", || {
        env.json(&app, &["workstream", "Keep", "--json"])["slots"].as_array().is_some_and(|s| s.iter().any(|s| s["branch"] == "feat/keep" && Path::new(s["path"].as_str().unwrap()).join("wip.txt").exists()))
    });
    ui.wait_gone_text("▫ feat/keep");
}

#[test]
fn a_workstream_is_renamed_from_the_command_line() {
    let env = Env::new();
    let app = env.repo("app");
    let ui = env.attach(&app);
    ui.prefix("S");
    ui.claude_id();
    // From inside it (its Claude, in its folder): just the new name.
    ui.line("sh velmux workstream --rename \"Try the new sidebar\"");
    ui.wait_for("renamed scratch to Try the new sidebar");
    ui.wait_for("│Try the new sidebar · claude");
    // From anywhere: by name.
    let out = env.velmux(&app, &["workstream", "Try the new sidebar", "--rename", "Sidebar notes"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    ui.wait_for("│Sidebar notes · claude");
    let none = env.velmux(&app, &["workstream", "nope", "--rename", "x"]);
    assert!(!none.status.success() && String::from_utf8_lossy(&none.stderr).contains("no workstream \"nope\""));
    // Outside any, without a name: it asks which.
    let which = env.velmux(&app, &["workstream", "--rename", "x"]);
    assert!(!which.status.success() && String::from_utf8_lossy(&which.stderr).contains("which workstream"));
}

#[test]
fn the_sidebar_scrolls_with_the_wheel() {
    let env = Env::new();
    // Enough repos that the sidebar runs past the screen.
    let names: Vec<String> = (0..30).map(|i| format!("repo{i:02}")).collect();
    let repos: Vec<_> = names.iter().map(|n| env.repo(n)).collect();
    for r in &repos[1..] {
        drop(env.attach(r));
    }
    let ui = env.attach(&repos[0]);
    ui.wait_for("⌂ base");
    env.until("the sidebar to run past the screen", || ui.find("SCRATCH").is_none());
    // The wheel over it scrolls down to its end…
    for _ in 0..10 {
        ui.send(b"\x1b[<65;5;15M");
    }
    ui.wait_for("SCRATCH");
    // …a row clicked down there is still the row under the pointer (a repo:
    // its page)…
    let (_, y) = ui.screen().lines().enumerate().find(|(_, l)| l.starts_with(" repo28")).map(|(y, l)| (l, y as u16)).unwrap();
    click_at(&ui, 0, 3, y + 1);
    ui.wait_for("click a row to go there");
    assert!(ui.screen().lines().any(|l| l.contains("│   repo28")), "{}", ui.screen());
    assert!(ui.find("SCRATCH").is_some(), "it stays scrolled:\n{}", ui.screen());
    // …and back up to the top.
    for _ in 0..10 {
        ui.send(b"\x1b[<64;5;15M");
    }
    ui.wait_for("WORKSTREAMS");
}

#[test]
fn a_workstreams_slots_and_parked_branches_hang_under_it() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    for b in ["feat/one", "feat/two"] {
        assert!(env.velmux(&app, &["claim", b, "--no-fetch", "--no-install"]).status.success());
    }
    let ui = env.attach(&app);
    ui.wait_for("◆ Two");
    move_slot(&ui, "feat/one", Some("Pair"));
    move_slot(&ui, "feat/two", None);
    // The one it left empty goes, and you aren't left in it.
    ui.wait_gone_text("◆ Two");
    ui.wait_for("│Pair");
    // Its slots are branches of its tree…
    ui.wait_for("├ ▪ feat/one");
    ui.wait_for("│   @1 app");
    ui.wait_for("└ ▪ feat/two");
    // …and so is a branch parked from it.
    let p = env.slot(&app, "slot-1")["path"].as_str().unwrap().to_string();
    env.run_in(Path::new(&p), "echo wip > wip.txt");
    assert!(env.velmux(Path::new(&p), &["release"]).status.success());
    ui.wait_for("├ ▪ feat/two");
    ui.wait_for("└ ▫ feat/one");
}

#[test]
fn the_pool_lists_repos_and_opens_one_with_its_slots() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    assert!(env.velmux(&app, &["claim", "feat/pooled", "--no-fetch", "--no-install"]).status.success());
    // A repo never set up has no pool yet: it says so (a claim makes one).
    drop(env.attach(&env.repo("plain")));
    let ui = env.attach(&app);
    // A line a repo: its free slots out of all of them.
    ui.wait_for("1/2 free");
    ui.wait_for("no slots");
    // In a workstream, its repo's line is closed: just the line.
    ui.click_on("◆ Pooled", false);
    ui.wait_for("│Pooled");
    env.until("its checkout row hidden", || ui.find("⌂ base").is_none());
    // Clicked, it opens: its checkout and its claimed slots, each going
    // where it's held; and its page in the pane area.
    // (app's line, by name: plain sorts first.)
    let app_row = || ui.screen().lines().position(|l| l.starts_with(" app ")).unwrap() as u16;
    click_at(&ui, 0, 3, app_row() + 1);
    ui.wait_for("⌂ base");
    ui.wait_for("1 feat/pooled → Pooled");
    ui.wait_for("click a row to go there");
    assert!(ui.screen().lines().any(|l| l.contains("│   2 free")), "{}", ui.screen());
    // The page's slot row goes to its workstream…
    let py = ui.screen().lines().position(|l| l.contains("│   1 feat/pooled")).unwrap() as u16;
    click_at(&ui, 0, 40, py + 1);
    ui.wait_for("│Pooled");
    // …and so does the sidebar's.
    click_at(&ui, 0, 3, app_row() + 1);
    ui.wait_for("click a row to go there");
    ui.click_on("1 feat/pooled", false);
    ui.wait_for("│Pooled");
    // Both slots taken: none free.
    assert!(env.velmux(&app, &["claim", "feat/more", "--no-fetch", "--no-install"]).status.success());
    ui.wait_for("0/2 free");
}

#[test]
fn an_empty_workstream_is_removed_from_the_command_line() {
    let env = Env::new();
    let app = env.repo("app");
    assert!(env.velmux(&app, &["init"]).status.success());
    assert!(env.velmux(&app, &["claim", "feat/held", "--no-fetch", "--no-install"]).status.success());
    let ui = env.attach(&app);
    ui.wait_for("◆ Held");
    let remove = |name: &str| env.velmux(&app, &["workstream", name, "--remove"]);
    let said = |o: &std::process::Output| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    // One holding a slot: release it first.
    let held = remove("Held");
    assert!(!held.status.success() && said(&held).contains("holds 1 slot"), "{}", said(&held));
    // One with its Claude open: close it first.
    let (_, y) = ui.find("WORKSTREAMS").unwrap();
    let plus = ui.screen().lines().nth(y as usize).unwrap().chars().take(32).collect::<String>().rfind('+').unwrap();
    ui.send(format!("\x1b[<0;{};{}M\x1b[<0;{};{}m", plus + 1, y + 1, plus + 1, y + 1).as_bytes());
    ui.wait_for("name for the workstream");
    ui.line("Spare");
    ui.claude_id();
    let busy = remove("Spare");
    assert!(!busy.status.success() && said(&busy).contains("pane(s) open"), "{}", said(&busy));
    let pane = env.json(&app, &["panes", "--json"]).as_array().unwrap().iter().find(|p| p["workstream"] == "Spare").unwrap()["pane"].as_u64().unwrap();
    assert!(env.velmux(&app, &["close-pane", &pane.to_string()]).status.success());
    env.until("its Claude closed", || env.json(&app, &["panes", "--json"]).as_array().unwrap().is_empty());
    // Empty: removed.
    let done = remove("Spare");
    assert!(done.status.success() && said(&done).contains("removed Spare"), "{}", said(&done));
    ui.wait_gone_text("◆ Spare");
    let none = remove("Spare");
    assert!(!none.status.success() && said(&none).contains("no workstream \"Spare\""));
}

#[test]
fn a_repo_is_removed_from_the_command_line() {
    let env = Env::new();
    let (app, api) = (env.repo("app"), env.repo("api"));
    for repo in [&app, &api] {
        assert!(env.velmux(repo, &["init"]).status.success());
    }
    let ui = env.attach(&app);
    let said = |o: &std::process::Output| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let remove = |repo: &str| env.velmux(&app, &["remove-repo", repo]);
    ui.prefix("a");
    ui.claude_id();
    let busy = remove("app");
    assert!(!busy.status.success() && said(&busy).contains("pane(s) open"), "{}", said(&busy));
    let none = remove("nope");
    assert!(!none.status.success() && said(&none).contains("no repo \"nope\""), "{}", said(&none));
    // Claiming a slot in the other repo by its path opens it here.
    let n = env.json(&app, &["panes", "--json"])[0]["pane"].to_string();
    let claim = Command::new(VELMUX)
        .args(["claim", "feat/x", "--repo", api.to_str().unwrap(), "--no-fetch", "--no-install"])
        .current_dir(&app)
        .envs(env.vars())
        .env("VELMUX_PANE", &n)
        .output()
        .unwrap();
    assert!(claim.status.success(), "{}", said(&claim));
    let held = remove("api");
    assert!(!held.status.success() && said(&held).contains("in use"), "{}", said(&held));
    // Its checkout deleted: removed by path, though a slot was in use, and not saved.
    let path = velmux_pool::sys::Canonical::canonical(api.as_path()).unwrap();
    std::fs::remove_dir_all(&api).unwrap();
    let gone = remove(path.to_str().unwrap());
    assert!(gone.status.success() && said(&gone).contains("already gone"), "{}", said(&gone));
    let again = remove("api");
    assert!(!again.status.success() && said(&again).contains("(open: app)"), "{}", said(&again));
}

#[test]
fn freeing_a_merged_slot_frees_only_that_one() {
    let env = Env::new();
    let app = env.repo("app");
    env.run_in(&app, "git remote add origin https://github.com/acme/app.git");
    assert!(env.velmux(&app, &["init"]).status.success());
    for b in ["feat/done", "feat/wip"] {
        assert!(env.velmux(&app, &["claim", b, "--no-fetch", "--no-install"]).status.success());
    }
    let done = env.slot(&app, "slot-1");
    env.run_in(Path::new(done["path"].as_str().unwrap()), "echo x > x && git add x && git commit -qm x");
    let prs = r#"[{"headRefName":"feat/done","number":5,"url":"https://github.com/acme/app/pull/5","state":"MERGED","isDraft":false,"statusCheckRollup":[]}]"#;
    std::fs::write(env.root.join("prs.json"), prs).unwrap();
    let ui = env.attach(&app);
    ui.wait_for("◆ Wip");
    move_slot(&ui, "feat/done", Some("Pair"));
    move_slot(&ui, "feat/wip", None);
    ui.wait_for("@2 app");
    // Its merged slot's `⏏ free`: that slot, not the whole workstream.
    ui.click_on("⏏ free", false);
    ui.wait_for("y yes");
    let asked = ui.screen();
    assert!(asked.contains("slot-1") && !asked.contains("2 slot(s)"), "{asked}");
    ui.send(b"y");
    env.until("slot-1 free", || env.slot(&app, "slot-1")["status"] == "free");
    assert_eq!(env.slot(&app, "slot-2")["status"], "inuse", "the other slot stays");
    ui.wait_for("◆ Pair");
    ui.wait_for("▪ feat/wip");
}

#[test]
fn a_workstreams_passing_prs_show_their_check_on_the_count() {
    let env = Env::new();
    let app = env.repo("app");
    env.run_in(&app, "git remote add origin https://github.com/acme/app.git");
    assert!(env.velmux(&app, &["init"]).status.success());
    assert!(env.velmux(&app, &["claim", "feat/ok", "--no-fetch", "--no-install"]).status.success());
    let prs = r#"[{"headRefName":"feat/ok","number":3,"url":"https://github.com/acme/app/pull/3","state":"OPEN","isDraft":false,
        "statusCheckRollup":[{"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"SUCCESS"}]}]"#;
    std::fs::write(env.root.join("prs.json"), prs).unwrap();
    let ui = env.attach(&app);
    // All passing: the check is on the count, not a `✓` of its own (which is
    // a finished Claude's).
    ui.wait_for("1 PR✓");
    let row = ui.screen().lines().find(|l| l.contains("◆ Ok")).unwrap().to_string();
    assert!(row.contains("1 PR✓") && !row.contains("PR ✓"), "{row}");
}
