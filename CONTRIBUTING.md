# Contributing

Bug reports, ideas and pull requests are welcome, in English or Spanish. For anything bigger than a
fix, please open an issue first so we can agree on the approach before you spend time on it.

## Getting started

You need Rust 1.89 or later and a C compiler, because SQLite is built into the binary.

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
├── task.rs              Domain types: Task, Priority, Filter
├── tags.rs              The set of tags of a task
├── store/
│   ├── mod.rs           Reads and writes SQLite; the only module with SQL
│   └── migrations.rs    Schema versions
├── tui/
│   ├── mod.rs           Event loop of `qtask ui`
│   ├── app.rs           State, and what each key does
│   ├── view.rs          Drawing
│   ├── line.rs          A whole task written in one line
│   └── input.rs         Text field
├── render.rs            Tables, messages and JSON
├── style.rs             Shared colors
├── repo.rs              Project from the git repository
├── date.rs              Dates such as "fri" or "+3d"
└── text.rs              Text clean-up and comparison
tests/
└── cli.rs               End-to-end tests against the real binary
```

- To change the database schema, append a step to `MIGRATIONS` and never edit an existing one.
  Existing databases upgrade themselves the next time `qtask` runs.
- The field names of `Task` are the public format of `--json`: renaming one is a breaking change.
- Add user-visible changes to the `Unreleased` section of `CHANGELOG.md`.

## Releasing

1. Update `version` in `Cargo.toml`, run `cargo check` to refresh `Cargo.lock`, and rename
   `Unreleased` in `CHANGELOG.md` to the new version.
2. Commit, then tag and push: `git tag v0.2.0 && git push origin main v0.2.0`.

The release workflow builds the binaries and publishes them with the notes from the changelog.
