# Changelog

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Quick task text understands `a mediodía`, `al mediodía` and `mediodía` as 12:00, and
  `a medianoche`, `medianoche`, `at midnight` and `midnight` as 00:00 at the start of the due day.
- English times such as `half past 4` and `quarter past 9` are understood in quick task text.

### Fixed

- `qtask add` and `qtask edit` now accept Spanish weekdays such as `viernes` and `mié` with `--due`.

## [0.2.1] - 2026-12-27

### Fixed

- `qtask.exe` no longer needs the Visual C++ runtime, which a clean Windows does not have.

## [0.2.0] - 2026-12-27

qtask is now also a second screen: a panel for a spare laptop, a web page to run it from the PC, and
a system monitor for all your machines.

### Added

- `qtask panel`: clock, weather, tasks, focus, a note and the state of your PC, made to be read from
  a distance. It keeps the screen on while plugged in.
- `qtask web`: the tasks and the monitor in the browser, on this machine or, with a key, on any other
  of the network. In the panel, `r` shows its address and a code for the phone.
- `qtask connect`: sends the state of a machine to a panel. `--install` keeps it in the background.
- System monitor with the last hour of processor, memory, graphics card, temperature, network and
  disks, and warnings that name the program behind each problem.
- Tasks written as they are said, in English and Spanish: `Call the bank friday at 16:00 @home !`.
  A preview shows how the line is understood, and `--raw` turns it off.
- Times, with a notification when they arrive, and tasks that repeat.
- `qtask undo`, and undo in every view, up to a hundred steps back.
- `qtask today`, and `qtask add -` to add one task for each line of the input.
- Spanish in the panel, in `qtask ui` and in the browser.
- Installers for Linux, macOS and Windows, a Homebrew formula, a Scoop manifest, and packages for
  Debian, Fedora, Alpine and Arch.

### Changed

- Tasks are grouped by day in the full-screen views: late, today, coming up and without a date.
- `qtask add` looks for dates, `@project`, `#tag` and `!` in the title. Scripts that need the title
  untouched should use `--raw`.
- Tables show dates such as `Fri 15 Jan` instead of `2027-01-15`. `--json` does not change, apart
  from the new `time` and `repeat`.
- In `qtask ui`, `d` deletes without asking, because `u` brings the task back. Lines are written with
  `@project`, `#tag` and `!` instead of options.
- Building needs Rust 1.95.

The database upgrades itself the first time. Version 0.1.0 cannot open it afterwards.

## [0.1.0] - 2026-12-27

First public release.

### Added

- Tasks with title, project, priority, due date and tags, stored in a local SQLite database.
- Commands to add, list, search, complete, reopen, edit and delete tasks, and to show projects.
- Full-screen view (`qtask ui`) with filtering as you type.
- The current git repository as the default project, also from linked worktrees.
- Due dates as people type them: `tomorrow`, `fri`, `+3d`, `+2w`.
- Search, projects and tags that ignore case and accents.
- `--json` output for scripts.
- Completion scripts for bash, zsh, fish, elvish and PowerShell.

[Unreleased]: https://github.com/leofdezzz/qtask/compare/v0.2.1...HEAD
[0.2.1]: https://github.com/leofdezzz/qtask/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/leofdezzz/qtask/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/leofdezzz/qtask/releases/tag/v0.1.0
