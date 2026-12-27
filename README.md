# qtask

A fast task manager for developers who live in the terminal.

[![CI](https://github.com/leofdezzz/qtask/actions/workflows/ci.yml/badge.svg)](https://github.com/leofdezzz/qtask/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/leofdezzz/qtask)](https://github.com/leofdezzz/qtask/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**English** · [Español](README.es.md)

![Adding a task with one command, listing the pending ones and managing them in the full-screen view](assets/demo.gif)

- **Quick to write down.** `qtask add Fix the login -d fri`, and back to work. No quotes needed.
- **Knows where you are.** Inside a git repository, new tasks take its name as their project.
- **Commands and a full-screen view.** Complete, edit and filter as you type with `qtask ui`.
- **Yours.** One local SQLite file. No account, no sync, no telemetry.
- **Scriptable.** `--json` on every command that shows or changes tasks.
- **A single binary**, with nothing else to install.

## Installation

### Prebuilt binary

| System                | `TARGET`                                                       |
| --------------------- | -------------------------------------------------------------- |
| Linux, x86-64         | `x86_64-unknown-linux-musl`                                    |
| Linux, ARM64          | `aarch64-unknown-linux-musl`                                   |
| macOS, Apple silicon  | `aarch64-apple-darwin`                                         |
| macOS, Intel          | `x86_64-apple-darwin`                                          |
| Windows, x86-64       | Get the `.zip` from the [latest release][latest]               |

```sh
TARGET=x86_64-unknown-linux-musl
curl -fsSL https://github.com/leofdezzz/qtask/releases/latest/download/qtask-$TARGET.tar.gz | tar xz
mkdir -p ~/.local/bin && mv qtask-$TARGET/qtask ~/.local/bin/
```

Make sure `~/.local/bin` is in your `PATH`. Every release includes a `SHA256SUMS` file.

### From source

With [Rust](https://rustup.rs) 1.89 or later and a C compiler, because SQLite is built into the
binary:

```sh
cargo install --locked --git https://github.com/leofdezzz/qtask
```

### Shell completion

```sh
# bash, with the bash-completion package installed
mkdir -p ~/.local/share/bash-completion/completions
qtask completions bash > ~/.local/share/bash-completion/completions/qtask

# zsh, in any folder of your $fpath
qtask completions zsh > ~/.zfunc/_qtask

# fish
qtask completions fish > ~/.config/fish/completions/qtask.fish
```

It takes effect in new terminals. `elvish` and `powershell` are supported too.

## Usage

| Command                     | What it does                                       |
| --------------------------- | -------------------------------------------------- |
| `qtask`                     | List the pending tasks                             |
| `qtask ui`                  | Open the full-screen view                          |
| `qtask add <title>`         | Add a task                                         |
| `qtask list` (or `ls`)      | List tasks, with filters                           |
| `qtask search <text>`       | Search in titles, projects and tags                |
| `qtask done <id>...`        | Mark tasks as completed                            |
| `qtask reopen <id>...`      | Mark them as pending again                         |
| `qtask edit <id>`           | Change title, project, priority, date or tags      |
| `qtask rm <id>...`          | Delete tasks for good, without asking              |
| `qtask projects`            | Show every project and its number of tasks         |
| `qtask completions <shell>` | Print the completion script                        |

`qtask help <command>` shows every option.

### Add

```sh
qtask add Bump dependencies
qtask add "Write the migration guide" --project docs --priority high --due 2027-01-15
qtask add Review the PR -p web -P low -d fri -t review,frontend
```

Only the title is required. Quote it if it has characters that are special to your shell, such as
`'`, `&` or `#`.

- **Priority** (`-P`): `low`, `medium` (default) or `high`. Also `l`, `m` and `h`.
- **Due date** (`-d`): `2027-01-15`, `today`, `tomorrow`, a weekday (`fri`) or an offset (`+3d`,
  `+2w`). A weekday is always the next one, never today.
- **Tags** (`-t`): one or more, separated by commas, without spaces.
- **Project** (`-p`): inside a git repository it defaults to the name of its folder. Use
  `--no-project` to leave the task without one.

Mind the case: `-p` is the project and `-P` is the priority.

### List and search

```sh
qtask list -p api -P high       # filters can be combined
qtask list -p .                 # only the current repository
qtask list -t bug,frontend      # with all these tags
qtask list --status done        # pending (default), done or all
qtask search login oauth        # every word has to appear
```

Tasks are sorted by priority and then by due date. Overdue dates are red, and today's are yellow.

Searches include completed tasks, marked with `✓`. Searches, projects and tags ignore case and
accents.

### Organize

```sh
qtask done 1 4 7
qtask edit 2 -p web -d +1w
qtask edit 2 --no-due --no-project
qtask edit 2 -t urgent --untag frontend
```

If you give several ids and one of them does not exist, nothing changes.

### Full-screen view

`qtask ui` takes the same filters as `list`: try `qtask ui -p .`.

| Key                    | Action                                          |
| ---------------------- | ----------------------------------------------- |
| `↑` `↓` or `k` `j`     | Move; `g` and `G` go to the top and the bottom  |
| `space` or `enter`     | Complete or reopen                              |
| `a`                    | Add                                             |
| `e`                    | Edit                                            |
| `d`                    | Delete, after confirming                        |
| `/`                    | Filter as you type; `esc` clears the filter     |
| `tab`                  | Switch between pending, all and done            |
| `q`                    | Quit                                            |

Tasks are added and edited in one line, with the same syntax as `qtask add`:

```text
Fix the login #42 -p api -P high -d fri -t bug
```

Changes made from other terminals show up by themselves in a couple of seconds.

### Scripts

With `--json`, commands that show or change tasks always return a list:

```sh
qtask list --json | jq -r '.[] | select(.due != null) | "\(.due) \(.title)"'
id=$(qtask add Deploy --json | jq '.[0].id')
```

Every task has `id`, `title`, `project`, `priority`, `due`, `tags`, `created_at` and `completed_at`,
which is `null` while pending. Errors go to stderr, with exit code 1, or 2 if the command is
mistyped.

## Where your tasks are

In a single SQLite file:

| System  | Path                                                                        |
| ------- | --------------------------------------------------------------------------- |
| Linux   | `~/.local/share/qtask/qtask.db`, or inside `$XDG_DATA_HOME` if it is set     |
| macOS   | `~/Library/Application Support/qtask/qtask.db`                              |
| Windows | `%APPDATA%\qtask\qtask.db`                                                  |

To back them up, copy that file. To use another one, such as a list for a single repository:

```sh
qtask --db ./tasks.db list
export QTASK_DB=~/notes/qtask.db
```

Colors are left out when the output goes to a file or another program, or if `NO_COLOR` is set.

## Contributing

Bug reports, ideas and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). Changes
between versions are in the [changelog](CHANGELOG.md).

## License

[MIT](LICENSE)

[latest]: https://github.com/leofdezzz/qtask/releases/latest
