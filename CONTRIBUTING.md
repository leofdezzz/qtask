# Contributing

Bug reports, ideas and pull requests are welcome, in English or Spanish. For anything bigger than a
fix, please open an issue first so we can agree on the approach before you spend time on it.

## Getting started

You need Rust 1.95 or later and a C compiler, because SQLite is built into the binary.

```sh
cargo test
cargo run -- --db /tmp/qtask-dev.db ui   # does not touch your real tasks
```

Before opening a pull request, run what CI runs:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## How the code is organized

```text
src/
├── main.rs              Entry point and exit codes
├── cli.rs               Commands, options and argument validation
├── commands.rs          Runs each command
├── render.rs            Tables, messages and JSON
├── task.rs, tags.rs     Domain types
├── quick.rs             Reads a task written as people say it
├── date.rs, repeat.rs   Dates such as "fri" or "+3d", and repetitions
├── agenda.rs            Late, today, coming up: the order of the lists
├── store/               SQLite, undo and schema versions; the only module with SQL
├── tui/
│   ├── tasks.rs         The list, shared by `qtask ui` and the panel
│   ├── panel.rs         The panel
│   ├── monitor.rs       How a machine is doing
│   └── input.rs, widgets.rs
├── web/
│   ├── mod.rs           Server and API
│   └── page/            The page, without a build step: it goes inside the binary
├── system/              Measurements, their last hour and the warnings
├── connect/             `qtask connect` and how it runs in the background
├── shared.rs            What the panel and the web page have in common
├── focus.rs, weather.rs, awake.rs, notify.rs
└── config.rs, lang.rs, style.rs, repo.rs, text.rs
tests/                   End-to-end tests against the real binary
docs/                    The website, with the installers
packaging/               Linux packages, Homebrew and Scoop
scripts/demo/            How the pictures are made, from the real program with invented data
```

- To change the database schema, append a step to `MIGRATIONS` and never edit an existing one.
  Existing databases upgrade themselves the next time `qtask` runs.
- The field names of `Task` are the public format of `--json`: renaming one is a breaking change.
- Every text of the panel and of the page exists in English and Spanish, side by side in the code:
  `lang.pick("Tasks", "Tareas")`.
- Some terminal themes draw red as blue. A warning has to be readable without its color.
- Add user-visible changes to the `Unreleased` section of `CHANGELOG.md`.

## Releasing

1. Update `version` in `Cargo.toml`, run `cargo check` to refresh `Cargo.lock`, and rename
   `Unreleased` in `CHANGELOG.md` to the new version.
2. Commit, then tag and push: `git tag v0.3.0 && git push origin main v0.3.0`.

The release workflow builds the binaries and the packages, publishes them with the notes from the
changelog, updates `Formula/`, `bucket/`, `packaging/aur/` and `packaging/winget/`, and then installs that version in every way the README
mentions.

Three catalogs need their own account, so they are updated by hand once the release is out:

- **crates.io**: `cargo publish --locked`.
- **AUR**: copy `packaging/aur/PKGBUILD` and `.SRCINFO` to a clone of
  `ssh://aur@aur.archlinux.org/qtask-bin.git`, commit and push.
- **winget**: copy `packaging/winget/` to `manifests/l/leofdezzz/qtask/VERSION/` in a fork of
  `microsoft/winget-pkgs` and open a pull request.
