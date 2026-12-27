//! End-to-end tests: they run the real binary against a throwaway database.

use assert_cmd::Command;
use assert_cmd::cargo::cargo_bin_cmd;
use predicates::prelude::*;
use predicates::str::contains;
use serde_json::Value;
use tempfile::TempDir;

struct Qtask {
    dir: TempDir,
}

impl Qtask {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self { dir }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = cargo_bin_cmd!("qtask");
        // Its own configuration too, away from the one of whoever runs the tests.
        for variable in ["XDG_CONFIG_HOME", "XDG_STATE_HOME", "HOME", "APPDATA"] {
            command.env(variable, self.dir.path().join("home"));
        }
        // The folder does not exist yet, so this also covers its creation.
        command.env("QTASK_DB", self.dir.path().join("data/qtask.db"));
        // Away from this repository, which would become the default project.
        command.current_dir(self.dir.path());
        command.args(args);
        command
    }

    /// Runs a command that must succeed and returns what it printed.
    fn run(&self, args: &[&str]) -> String {
        let output = self.command(args).assert().success().get_output().clone();
        String::from_utf8(output.stdout).unwrap()
    }
}

#[test]
fn tasks_persist_and_show_all_their_fields() {
    let qtask = Qtask::new();
    let added = qtask.run(&[
        "add",
        "Fix",
        "login",
        "-p",
        "api",
        "-P",
        "high",
        "-d",
        "2099-01-15",
    ]);
    assert_eq!(
        added,
        "Added #1 Fix login (api, high, due Thu 15 Jan 2099)\n"
    );
    assert_eq!(
        qtask.run(&["list"]),
        "ID    PRIORITY  DUE          PROJECT  TITLE\n\
         1     high      15 Jan 2099  api      Fix login\n"
    );
}

#[test]
fn list_is_the_default_command_and_hides_completed_tasks() {
    let qtask = Qtask::new();
    qtask.run(&["add", "First"]);
    qtask.run(&["add", "Second"]);
    qtask.run(&["done", "1"]);

    let pending = qtask.run(&[]);
    assert!(pending.contains("Second") && !pending.contains("First"));

    let done = qtask.run(&["list", "--status", "done"]);
    assert!(done.contains("✓") && done.contains("First") && !done.contains("Second"));

    qtask.run(&["reopen", "1"]);
    assert!(qtask.run(&[]).contains("First"));
}

#[test]
fn search_ignores_accents_and_includes_completed_tasks() {
    let qtask = Qtask::new();
    qtask.run(&["add", "Mejorar la búsqueda"]);
    qtask.run(&["done", "1"]);
    assert!(qtask.run(&["search", "BUSQUEDA"]).contains("Mejorar"));
    assert_eq!(qtask.run(&["search", "nothing"]), "No tasks found.\n");
}

#[test]
fn edit_changes_only_what_is_asked() {
    let qtask = Qtask::new();
    qtask.run(&["add", "Task", "-p", "api", "-d", "2099-01-15"]);
    assert_eq!(
        qtask.run(&["edit", "1", "--no-due", "-P", "low"]),
        "Updated #1 Task (api, low)\n"
    );
    qtask
        .command(&["edit", "1"])
        .assert()
        .code(2)
        .stderr(contains("required"));
}

#[test]
fn rm_deletes_and_never_reuses_the_id() {
    let qtask = Qtask::new();
    qtask.run(&["add", "First"]);
    qtask.run(&["rm", "1"]);
    assert_eq!(qtask.run(&["list"]), "No tasks found.\n");
    assert!(qtask.run(&["add", "Second"]).contains("#2"));
}

#[test]
fn tags_can_be_added_removed_and_filtered() {
    let qtask = Qtask::new();
    assert_eq!(
        qtask.run(&["add", "Fix login", "-t", "ui,#bug", "--tag", "BUG"]),
        "Added #1 Fix login (medium, #bug #ui)\n"
    );
    qtask.run(&["add", "Other"]);

    let tagged = qtask.run(&["list", "-t", "bug"]);
    assert!(tagged.contains("Fix login  #bug #ui") && !tagged.contains("Other"));
    assert_eq!(
        qtask.run(&["edit", "1", "--untag", "bug,ui", "-t", "auth"]),
        "Updated #1 Fix login (medium, #auth)\n"
    );
}

#[test]
fn json_has_the_same_shape_for_every_task_command() {
    let qtask = Qtask::new();
    let json = |args: &[&str]| -> Value { serde_json::from_str(&qtask.run(args)).unwrap() };

    let added = json(&[
        "add",
        "Diseño",
        "-p",
        "web",
        "-d",
        "2099-01-15",
        "-t",
        "ui",
        "--json",
    ]);
    let task = &added[0];
    assert_eq!(task["id"], 1);
    assert_eq!(task["title"], "Diseño");
    assert_eq!(task["project"], "web");
    assert_eq!(task["priority"], "medium");
    assert_eq!(task["due"], "2099-01-15");
    assert_eq!(task["tags"], serde_json::json!(["ui"]));
    assert!(task["created_at"].is_string());
    assert!(task["completed_at"].is_null());

    assert_eq!(json(&["--json"]), added);
    assert!(json(&["done", "1", "--json"])[0]["completed_at"].is_string());
    assert_eq!(json(&["list", "--json"]), serde_json::json!([]));
    assert_eq!(
        json(&["projects", "--json"]),
        serde_json::json!([{"name": "web", "pending": 0, "done": 1}])
    );
}

#[test]
fn the_git_repository_is_the_default_project() {
    let qtask = Qtask::new();
    let repo = qtask.dir.path().join("my-app");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    let in_repo = |args: &[&str]| qtask.command(args).current_dir(&repo).assert().success();

    in_repo(&["add", "Here"]).stdout("Added #1 Here (my-app, medium)\n");
    in_repo(&["add", "Nowhere", "--no-project"]).stdout("Added #2 Nowhere (medium)\n");
    in_repo(&["add", "Elsewhere", "-p", "api"]).stdout("Added #3 Elsewhere (api, medium)\n");
    in_repo(&["list"]).stdout(contains("Here").and(contains("Elsewhere")));
    in_repo(&["list", "-p", "."]).stdout(contains("Here").and(contains("Elsewhere").not()));
    in_repo(&["edit", "3", "-t", "x"]).stdout(contains("(api, medium, #x)"));

    qtask
        .command(&["list", "-p", "."])
        .assert()
        .code(2)
        .stderr(contains("not a git repository"));
}

#[test]
fn completions_do_not_create_a_database() {
    let qtask = Qtask::new();
    for shell in ["bash", "zsh", "fish"] {
        assert!(qtask.run(&["completions", shell]).contains("reopen"));
    }
    assert!(!qtask.dir.path().join("data").exists());
}

#[test]
fn the_full_screen_view_needs_a_terminal() {
    let qtask = Qtask::new();
    qtask
        .command(&["ui"])
        .assert()
        .code(1)
        .stderr(contains("interactive terminal"));
}

#[test]
fn projects_are_counted() {
    let qtask = Qtask::new();
    qtask.run(&["add", "One", "-p", "api"]);
    qtask.run(&["add", "Two", "-p", "api"]);
    qtask.run(&["done", "2"]);
    assert_eq!(
        qtask.run(&["projects"]),
        "PROJECT  PENDING  DONE\n\
         api      1        1\n"
    );
}

#[test]
fn errors_go_to_stderr_with_a_failure_code() {
    let qtask = Qtask::new();
    qtask
        .command(&["done", "42"])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr("error: task #42 does not exist\n");
    qtask
        .command(&["add", "Task", "--due", "someday"])
        .assert()
        .code(2)
        .stderr(contains("expected YYYY-MM-DD"));
}

#[test]
fn a_task_is_added_as_it_is_said() {
    let qtask = Qtask::new();
    qtask.run(&[
        "add", "Pagar", "el", "alquiler", "cada", "mes", "@casa", "#dinero", "!",
    ]);
    let json = qtask.run(&["list", "--json"]);
    let task = &serde_json::from_str::<Value>(&json).unwrap()[0];
    assert_eq!(task["title"], "Pagar el alquiler");
    assert_eq!(task["project"], "casa");
    assert_eq!(task["priority"], "high");
    assert_eq!(task["tags"][0], "dinero");
    assert!(task["repeat"].as_str().unwrap().starts_with("1m"));

    // The options win, and --raw takes the title as it is.
    qtask.run(&[
        "add",
        "Demo tomorrow",
        "-d",
        "2099-01-15",
        "--time",
        "16:00",
    ]);
    qtask.run(&["add", "--raw", "Watch Black Friday"]);
    let list = qtask.run(&["list"]);
    assert!(list.contains("15 Jan 2099 16:00"), "{list}");
    assert!(list.contains("Watch Black Friday"), "{list}");
}

#[test]
fn several_tasks_can_be_added_at_once() {
    let qtask = Qtask::new();
    let mut command = qtask.command(&["add", "-", "-p", "home"]);
    command
        .write_stdin("Buy bread\n\n  Buy milk !\n")
        .assert()
        .success();
    let list = qtask.run(&["list"]);
    assert!(
        list.contains("high") && list.contains("Buy bread"),
        "{list}"
    );
    // One undo takes all of them back.
    qtask.run(&["undo"]);
    assert_eq!(qtask.run(&["list"]), "No tasks found.\n");
}

#[test]
fn today_shows_what_is_due_and_undo_brings_it_back() {
    let qtask = Qtask::new();
    qtask.run(&["add", "Now", "today"]);
    qtask.run(&["add", "Later", "+3d"]);
    qtask.run(&["add", "Someday"]);
    let today = qtask.run(&["today"]);
    assert!(today.contains("Now") && !today.contains("Later") && !today.contains("Someday"));

    qtask.run(&["done", "1"]);
    let undone = qtask.run(&["undo"]);
    assert!(
        undone.starts_with("Not completed any more: #1 Now"),
        "{undone}"
    );
    assert!(qtask.run(&["today"]).contains("Now"));
}

#[test]
fn a_repeating_task_comes_back() {
    let qtask = Qtask::new();
    qtask.run(&["add", "Water plants", "--repeat", "2d", "-d", "2099-01-15"]);
    let done = qtask.run(&["done", "1"]);
    assert!(done.contains("Next is #2 Water plants"), "{done}");
    assert!(done.contains("due Sat 17 Jan 2099, every 2 days"), "{done}");
}

#[test]
fn connecting_needs_a_whole_address() {
    let qtask = Qtask::new();
    let missing = qtask.command(&["connect"]).assert().failure();
    missing.stderr(contains("which panel?"));
    let no_key = qtask
        .command(&["connect", "http://127.0.0.1:1/"])
        .assert()
        .failure();
    no_key.stderr(contains("no key"));
}
