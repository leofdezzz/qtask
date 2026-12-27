<p align="center">
  <a href="https://leofdezzz.github.io/qtask/"><img src="docs/images/sync.gif" alt="Writing a task in the browser of the PC: it appears at once in the panel of the laptop, and so does the focus when it starts"></a>
</p>

<h1 align="center">qtask</h1>

<p align="center"><b>Give your old laptop a job.</b><br>Your tasks, your focus and your PC, on the screen next to you.</p>

<p align="center">
  <a href="https://github.com/leofdezzz/qtask/releases/latest"><img src="https://img.shields.io/github/v/release/leofdezzz/qtask?color=ffcf1a&labelColor=17202e" alt="Latest release"></a>
  <a href="https://github.com/leofdezzz/qtask/actions/workflows/ci.yml"><img src="https://github.com/leofdezzz/qtask/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/Linux%20%7C%20macOS%20%7C%20Windows-17202e" alt="Linux, macOS and Windows">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-17202e" alt="MIT license"></a>
  <a href="https://ratatui.rs"><img src="https://img.shields.io/badge/built_with-Ratatui-17202e?labelColor=17202e&color=ffcf1a" alt="Built with Ratatui"></a>
</p>

<p align="center"><b>English</b> | <a href="README.es.md">Español</a> | <a href="https://leofdezzz.github.io/qtask/">Website</a></p>

qtask turns a spare laptop into a second screen with what is due, the focus you are in and how your PC
is doing. Write a task in the browser of the PC you work on, on your phone or in any terminal, and it
shows up on the laptop. With a single machine it works just as well.

- **Tasks as you say them.** `Call the bank friday at 16:00 @home`, in English or in Spanish.
- **A real system monitor.** It says what is wrong, since when, and which program is behind it.
- **Everything can be undone**, in every place, up to a hundred steps back.
- **Yours.** One file on your disk. No account, no telemetry, nothing else to install.

## Install

Linux and macOS:

```sh
curl -fsSL https://leofdezzz.github.io/qtask/install.sh | sh
```

Windows, in PowerShell:

```powershell
irm https://leofdezzz.github.io/qtask/install.ps1 | iex
```

<details>
<summary><b>Homebrew, Scoop, Debian, Fedora, Arch, Alpine, Cargo and plain downloads</b></summary>

| With                  | Command                                                                                                            |
| --------------------- | ------------------------------------------------------------------------------------------------------------------ |
| Homebrew              | `brew tap leofdezzz/qtask https://github.com/leofdezzz/qtask`<br>`brew install leofdezzz/qtask/qtask`               |
| Scoop                 | `scoop install https://raw.githubusercontent.com/leofdezzz/qtask/main/bucket/qtask.json`                            |
| Debian, Ubuntu        | `curl -fsSLO https://github.com/leofdezzz/qtask/releases/latest/download/qtask-x86_64.deb`<br>`sudo apt install ./qtask-x86_64.deb` |
| Fedora                | `sudo dnf install https://github.com/leofdezzz/qtask/releases/latest/download/qtask-x86_64.rpm`                    |
| Arch, Omarchy         | `curl -fsSLO https://github.com/leofdezzz/qtask/releases/latest/download/qtask-x86_64.pkg.tar.zst`<br>`sudo pacman -U ./qtask-x86_64.pkg.tar.zst`              |
| cargo-binstall        | `cargo binstall qtask` |
| Cargo, from source    | `cargo install --locked qtask` |

On ARM, change `x86_64` for `aarch64`. The [latest release][latest] has every binary, the `.apk` for
Alpine and a `SHA256SUMS` file, which the installers check. Building needs
[Rust](https://rustup.rs) 1.95 or later and a C compiler, because SQLite goes inside the binary.

The scripts install to `~/.local/bin`, or to `%LOCALAPPDATA%\Programs\qtask` on Windows, without
administrator rights. Run them again to update.

</details>

## Set up the second screen

1. **On the laptop**, run `qtask panel` and press <kbd>r</kbd>, then <kbd>Enter</kbd>. It shows an
   address, and a code for the camera of your phone.
2. **On the PC**, open that address in the browser. That is the whole of it: there is nothing to
   install on the PC to manage the tasks.
3. **To see how the PC is doing**, install qtask on it too and run the command that the panel shows:

   ```sh
   qtask connect "http://192.168.0.10:7979/#k7p2m9xq" --install
   ```

   It stays in the background, also after a restart. `qtask connect --uninstall` removes it.

With one machine, `qtask web` opens the same page, and `qtask panel` is just as good in a corner of
the screen.

> [!NOTE]
> If the PC cannot open the address, the firewall of the laptop is closed. The panel shows the
> command that opens the port only to your network.

## What it does

### Write it the way you say it

![Adding a task in the terminal: the line is explained while it is being typed](docs/images/demo.gif)

One line is enough, and the preview shows how it is understood:

| You write                                    | You get                                              |
| -------------------------------------------- | ---------------------------------------------------- |
| `Call the bank friday at 16:00 @home`        | Next Friday at 16:00, in the project `home`          |
| `Pay the rent every month on jan 1 #money`   | It comes back each month when you complete it        |
| `Fix the login ! @web`                       | Urgent. Without a date, it waits at the end          |
| `Dentist on 14 jan at 9:30 !low`             | Not urgent                                           |
| `"Black Friday" banner tomorrow`             | Quotes protect what is not a date                    |

Dates count at the start or at the end of the line, so `Prepare Monday meeting` keeps its title.
Late tasks come first, then today's in order, then the rest. Tasks with a time send a notification.
Paste a list and each line becomes a task.

### Know what is wrong, and who is behind it

![The system page with a warning, "Memory almost full: 96 %, mostly firefox", and charts of the processor, memory, graphics card and temperature](docs/images/system.webp)

Processor and each of its threads, memory, NVIDIA and AMD graphics cards, temperature, network,
disks and processes, over the last hour and for as many machines as you connect. When something
reaches its limit, the first line says it: _Memory almost full: 96 %, mostly firefox_. Later it stays
in the list of warnings, with its times.

### Read it from the other side of the desk

![The panel in a terminal, with the clock in big digits, the tasks by day and the load of the PC](docs/images/panel.webp)

Clock, weather, tasks, focus and a note. The panel keeps the screen on while the laptop is plugged
in, and lets it sleep on battery. It uses about 11 MB of memory and 1 % of a processor core.

The focus goes in rounds of 25 minutes with breaks of 5, and a long one after four. Start it on a
task and the sign at the top of the page fills up as the round goes on.

## Commands

| Command                     | What it does                                                     |
| --------------------------- | ---------------------------------------------------------------- |
| `qtask`                     | List the pending tasks                                           |
| `qtask today`               | Only what is due today or late                                   |
| `qtask add <line>`          | Add a task; with `-`, one for each line of the input             |
| `qtask done <id>...`        | Complete tasks; `reopen` brings them back                        |
| `qtask edit <id>`           | Change title, project, priority, date, time, repetition or tags  |
| `qtask rm <id>...`          | Delete tasks                                                     |
| `qtask undo`                | Revert the last change, whatever it was                          |
| `qtask list`, `search`      | Filter by project, tag, priority, status or text                 |
| `qtask ui`                  | The tasks in full screen                                         |
| `qtask panel`               | The second screen                                                |
| `qtask web`                 | The page in the browser; `--lan` lets the network in             |
| `qtask connect <address>`   | Send the state of this machine to a panel                        |

`qtask help <command>` has the details. Inside a git repository, new tasks take its name as their
project.

<details>
<summary><b>Keys of <code>qtask ui</code> and <code>qtask panel</code></b></summary>

| Key                       | Action                                             |
| ------------------------- | -------------------------------------------------- |
| <kbd>a</kbd>, <kbd>e</kbd> | Add, edit; <kbd>tab</kbd> completes `@` and `#`   |
| <kbd>space</kbd>          | Done, or pending again                             |
| <kbd>d</kbd>, <kbd>u</kbd> | Delete, undo                                      |
| <kbd>t</kbd>              | For today                                          |
| <kbd>></kbd>, <kbd><</kbd> | A day later, a day earlier                        |
| <kbd>w</kbd>, <kbd>0</kbd> | A week later, no date                             |
| <kbd>+</kbd>, <kbd>-</kbd> | More or less urgent                               |
| <kbd>/</kbd>, <kbd>p</kbd> | Search, only one project                          |
| <kbd>tab</kbd>            | Pending, all or done                               |
| <kbd>f</kbd>              | Panel: focus on the selected task, pause and go on |
| <kbd>F</kbd>, <kbd>S</kbd> | Panel: skip the phase, stop                       |
| <kbd>1</kbd>, <kbd>2</kbd> | Panel: your day, the system                       |
| <kbd>n</kbd>, <kbd>c</kbd> | Panel: note, city for the weather                 |
| <kbd>r</kbd>, <kbd>z</kbd> | Panel: connect, keep the screen on or not         |

In the browser, <kbd>n</kbd> goes to the new task, <kbd>/</kbd> to the search, and
<kbd>Ctrl</kbd> <kbd>Z</kbd> undoes.

</details>

<details>
<summary><b>Scripts</b></summary>

With `--json`, every command that shows or changes tasks returns a list:

```sh
qtask list --json | jq -r '.[] | select(.due != null) | "\(.due) \(.title)"'
id=$(qtask add Deploy --json | jq '.[0].id')
grep -h TODO src/*.rs | qtask add - --raw --project api
```

Each task has `id`, `title`, `project`, `priority`, `due`, `time`, `repeat`, `tags`, `created_at` and
`completed_at`, which is `null` while pending. Errors go to stderr with exit code 1, or 2 if the
command is mistyped. `--raw` takes the title as it is, without looking for dates.

</details>

<details>
<summary><b>Settings</b></summary>

All of them are optional, in `~/.config/qtask/config.toml`
(`~/Library/Application Support/qtask` on macOS, `%APPDATA%\qtask` on Windows):

```toml
language = "auto"      # or "en", "es"

[focus]                # minutes
work = 25
rest = 5
long_rest = 15

[panel]
keep_awake = true      # keep the screen on while plugged in

[web]
enabled = false        # let the network in when the panel opens
port = 7979

[limits]               # from where on it warns, in % and °C
cpu = 90
memory = 90
temperature = 90
disk = 92
```

The tasks are in a single SQLite file: `~/.local/share/qtask/qtask.db`,
`~/Library/Application Support/qtask/qtask.db` or `%APPDATA%\qtask\qtask.db`. `--db` and `QTASK_DB`
use another one. Copy it and you have a backup.

</details>

<details>
<summary><b>Shell completion</b></summary>

The packages and Homebrew include it. Otherwise:

```sh
qtask completions bash > ~/.local/share/bash-completion/completions/qtask
qtask completions zsh > ~/.zfunc/_qtask        # any folder of your $fpath
qtask completions fish > ~/.config/fish/completions/qtask.fish
```

</details>

## Privacy

Nobody counts what you do. `qtask panel` and `qtask web` go out to the internet only for two things:
the forecast of [Open-Meteo](https://open-meteo.com), if you choose a city, and the time it takes to
open a connection to a public DNS server (`1.1.1.1` or `8.8.8.8`), without sending anything.

The page is closed to the network until you open it, and then it needs the key of the address.
Whoever has the key can read and change your tasks. It travels **without encryption**: use it at
home, not in the network of a café.

## What it cannot do yet

- Temperatures depend on what each system tells. Windows often says nothing without administrator
  rights.
- Graphics cards are read on NVIDIA everywhere, and on AMD only on Linux.
- Keeping the screen on works on Linux desktops with the `org.freedesktop.ScreenSaver` service, and
  on macOS.
- Tasks do not sync between databases. There is one, and every device opens it.

## Contributing

Reports, ideas and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). What changes in
each version is in the [changelog](CHANGELOG.md).

If qtask has given a laptop of yours a second life, a star helps other people find it.

[MIT](LICENSE) license. The page uses the [Barlow](https://github.com/jpt/barlow) typeface, under the
[Open Font License](licenses/Barlow-OFL.txt).

[latest]: https://github.com/leofdezzz/qtask/releases/latest
