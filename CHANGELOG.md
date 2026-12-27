# Changelog

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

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

[Unreleased]: https://github.com/leofdezzz/qtask/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/leofdezzz/qtask/releases/tag/v0.1.0
