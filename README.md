# Orchestra

**A desktop dashboard for your projects and the AIs that work on them**: Claude Code, Codex,
GitHub Copilot CLI, Mistral Vibe and others. It runs on macOS, Windows and Linux, in English and
in French.

Your data stays on your computer: no Orchestra account, no Orchestra subscription, no company
server. The AIs are your own, on the subscriptions you already have.

![The dashboard: a question to answer, the task flow and the four teams](docs/captures/accueil.png)

The AIs read and write in Orchestra through **MCP**. When it starts, the app plugs itself into the
ones it finds on the computer.

## What it does

### Projects the AIs keep up to date

A project has its code folder, its status, a **state of play** (done, in progress, blockers) and
**steps** that the AIs tick off as they work. Their questions show at the top of the page, and you
answer them there. The project's docs (README, `docs/`, `CLAUDE.md`…) are brought in as pages, and
a terminal is built in.

![A project page: an AI's question, the task flow and the next steps of each team](docs/captures/projet.png)

### Teams, and tasks that go from one to the next

A space starts with four teams: **Design, Development, Tests and Security**. You choose which
people and which AIs are in each one.

- **Sorting.** When you write a request, an AI can sort it: a simple task for one team, or a new
  feature split into sub-tasks, one per useful team.
- **Order.** A sub-task starts only when the ones it depends on are finished. The last one then
  waits to be merged into the main branch.
- **Sending back.** Tests and Security can refuse a piece of work, with a reason. It returns to
  Development. After three returns in a row, you are asked instead.
- **Choice of AI.** A team with several AIs can let Orchestra pick one for each task, from fixed
  rules: what the task needs, what is left of each subscription, and the price of the model. This
  is off by default.

### Mockups to choose from

For a Design task, the AI prepares one to three mockups, each with a sheet of its colours, sizes
and texts. You compare them, then choose one, ask for others, or go on without. The AIs that build
the feature receive the mockup you chose, and the Tests team compares the finished screen with it.

### Debates before a decision

Two AIs with opposite roles discuss a feature idea or a question for a few rounds. A neutral
arbiter then sums up where they agree, where they don't, the risks and its recommendation. You
decide.

### AIs that work on their own

An AI goes through the open steps of a project one by one, in a **separate copy of the
repository**, on its own branch. In a code project, Orchestra runs the build and the tests itself
after each step, and again before a merge (not after Codex, which works in a sandbox). You merge
the branch or discard it; a project can also be set to merge by itself when everything passes.

A session stops before it uses the part of the subscription you keep for yourself, and can start
again when the quota resets. See [docs/mode-autonome.md](docs/mode-autonome.md).

![The AI sessions page: a session at work, the reserve of the subscription and the common rules](docs/captures/orchestration.png)

### An inbox

The AIs' questions, the ends of sessions, the reports and the app's messages arrive in one place: « To deal with » holds only what waits for something you do, « Activity » the rest.
Another AI, the **responder**, reads the project first: it answers what it can find there, and
passes on to you what only you can decide, with the options and its recommendation. A Telegram or
Discord bot can bring the questions to your phone (off by default).

![The inbox: an AI's question, the responder's analysis and the options](docs/captures/boite-de-reception.png)

### Skills

Skills are folders of instructions that AIs can load. Orchestra lists those on your computer, adds
new ones from GitHub or from a folder, and suggests some that suit a project. Each skill added is
**scanned** for known signs of danger before you can switch it on. The scan can't prove that a
skill is safe. A skill you switch on in a project also serves the AIs working on their own there:
they get its instructions, never extra tools, and never a skill in which the scan found a danger.

### Crafting Apps

Orchestra can install and plug in the 14 [Crafting Apps](docs/ia-et-mcp.md#les-apps-craft), such as
WordCraft, DeckCraft, GridCraft, PdfCraft and FigCraft. The AIs use them to write documents,
slides, spreadsheets and PDFs, or to draw. Each one is off until you switch it on. Not every app
publishes its tool for every system.

### Pages and databases

Pages are made of blocks: type `/` to choose a kind, drag to move them. Databases show as a table,
a Kanban board or a list.

| A page | A database |
|---|---|
| ![A page of notes: headings, list, checkboxes and quote](docs/captures/page.png) | ![A database of contacts as a table: select, text and checkbox columns](docs/captures/base-de-donnees.png) |

### And also

- **Versions**: commit, push and publish a GitHub release, with a GitHub account chosen for each
  project.
- **Known vulnerabilities**: a daily check of the dependencies of Rust and npm projects, to switch
  on for each project.
- **Working together**: « Invite », at the top of a page, copies a link that the other person pastes
  in « Join ». Work live on the same network or remotely, encrypted, or through the server of a team
  space that you host yourself. See
  [docs/collaboration-serveur.md](docs/collaboration-serveur.md).

---

## Supported AIs

| AI | Plugged in through MCP | Can work on its own |
|---|---|---|
| Claude Code | yes | yes |
| Codex | yes | yes |
| GitHub Copilot CLI | yes | macOS and Linux |
| Mistral Vibe | yes | macOS and Linux |
| OpenCode, Kimi Code, Qwen Code, Kiro CLI | yes | no |
| Claude desktop app, Cursor | yes | no |
| Antigravity CLI | no: only installed and opened from Orchestra | no |

Orchestra starts an AI on its own only if it can read how much of the subscription is used.
Another terminal AI can be added by hand, with its name and its command.

## Using fewer tokens

What Orchestra does today to spend less of your subscriptions:

- **Shorter command outputs.** In autonomous sessions, [RTK](https://github.com/rtk-ai/rtk) shortens
  the output of shell commands before the AI reads it. It is wired for **Claude Code only**, and
  comes with the macOS and Linux versions. Your own Claude Code sessions are not changed.
- **A compact project state.** Autonomous sessions read the project's state before each step. They
  get the current steps in full, and only the beginning of later steps and of decisions. The full
  text is one call away. Measured once, on a copy of Orchestra's own project: 33,180 characters
  before, 14,651 after (−56%).
- **Light models for small requests.** Commit messages, release notes and sorting text into tasks
  go to the cheapest light model available, such as Haiku with Claude Code. When a session starts,
  Orchestra can also match the model to the difficulty of the step.
- **A reserve you keep.** Sessions stop before the last 5% of the week, and at 60% of the 5-hour
  window. These are the defaults: you can change them, for each AI.

Settings › AIs and accounts › Token savings shows an estimate for the last 7 days. Files read by the
AIs are never shortened: they need the exact text to edit them.

## Install

Download the file for your system from the [GitHub releases](../../releases):

| System | File |
|---|---|
| macOS (Apple silicon and Intel) | `.dmg` |
| Windows | `.exe` installer, portable `.exe`, or `.zip` |
| Linux (x86-64) | `.deb` or `.tar.gz` |

The macOS app is signed and notarized by Apple. The Windows files are not signed, so Windows may
show a warning the first time.

Once installed, Orchestra looks for new versions in the releases of this repository and can update
itself.

## Plug in an AI

There is usually nothing to do: Orchestra adds itself as an MCP server to the supported AIs it
finds. **Settings › AIs and accounts** lets you plug each one in or out.

If you don't have the AI yet, « Install » in the same place installs it in the built-in terminal,
where you then sign in to your account. Orchestra sees neither your password nor your token.

By hand, for Claude Code:

```sh
claude mcp add orchestra -- /path/to/orchestra mcp
```

Once plugged in, an AI can read a project's state, update it, tick off steps, or put a question in
your inbox. The tools, and what the AIs are allowed to do, are in
[docs/ia-et-mcp.md](docs/ia-et-mcp.md).

## Command line

The commands have French names, and so do their messages.

```text
orchestra ouvrir                    open the window, or bring it to the front
orchestra ouvrir --espace <id>      open one more window, on this space
orchestra orchestra://page/<id>     open the window on this page
orchestra mcp                       MCP server (stdio), for an AI
orchestra statusline                status line for Claude Code (reads the use of the subscription)
orchestra nettoyer                  before uninstalling: unplug the AIs, put back their settings
orchestra export <folder>           export every page as Markdown
orchestra import <file.md>          import a Markdown file as a page
orchestra serveur [port] [code]     live meeting point, without a window (port 7878)
orchestra equipe [port]             team server: a space shared by its members (port 7879)
orchestra equipe inviter …          a single-use invitation, valid for 24 hours
orchestra equipe membres            the members, their roles and keys
orchestra aide                      every command, including the other team server ones
orchestra version                   the version
```

Without an argument, from a terminal, `orchestra` exits at once and shows nothing.

Your data is in `workspace.json` and the files next to it, in the first of these folders that is
set:

1. `$ORCHESTRA_DIR`;
2. the folder chosen in the settings (« Change folder », applied at the next start);
3. your user data folder (`~/Library/Application Support/orchestra` on macOS).

## Build from source

You need [Rust](https://rustup.rs) 1.95 or later.

```sh
cargo run --release -- ouvrir   # open the window
cargo test                      # run the tests
packaging/build-macos.sh        # build Orchestra.app (macOS)
```

On Linux, install the windowing libraries first:
`libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev`.

## Documentation

These pages are in French.

| Page | Content |
|---|---|
| [docs/architecture.md](docs/architecture.md) | The modules of the code and how they fit together |
| [docs/ia-et-mcp.md](docs/ia-et-mcp.md) | The MCP tools, plugging in, accounts, what the AIs may do |
| [docs/mode-autonome.md](docs/mode-autonome.md) | Autonomous sessions: steps, checks, limits, reports, vulnerability watch |
| [docs/notifications.md](docs/notifications.md) | Inbox, error windows, confirmations |
| [MECHANICS.md](MECHANICS.md) | The rules sheet: sizes, shortcuts, colours, data |
| [docs/collaboration-serveur.md](docs/collaboration-serveur.md) | Working together: spaces, server, the space's AIs |
| [docs/processus.md](docs/processus.md) | The processes Orchestra starts |
| [docs/permissions-macos.md](docs/permissions-macos.md) | Signing and the Screen Recording permission on macOS |
| [docs/demarrage-leger.md](docs/demarrage-leger.md) | What an autonomous session loads when it starts |
| [docs/audit-pages.md](docs/audit-pages.md) | An audit of the app's screens |
| [docs/captures](docs/captures) | The screenshots of this page, made with sample data |

## Publish a version

The « Publish a version » button of a project, or a `vX.Y.Z` tag pushed by hand, starts the
[`.github/workflows/release.yml`](.github/workflows/release.yml) workflow. It builds the macOS,
Windows and Linux apps and attaches them to the GitHub release. The tests run on every push to
`main`.

## Licence

GNU Affero General Public License, version 3 or any later version (AGPL-3.0-or-later): see
[LICENSE](LICENSE).
