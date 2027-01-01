<div align="center">

<img src="src-tauri/icons/128x128.png" width="88" alt="">

# GH Finishline Tracker

**See which project is closest to done, and push it over the finish line.**

A local-first desktop workspace for developers who juggle several projects.<br>
Projects, tasks, subscriptions, income, expenses, docs and reports are plain Markdown files on your disk.<br>
AI agents work with them through a local MCP server.

[Download](https://github.com/ghostWDFR/GH-Finishline-Tracker/releases) ·
[Features](#features) ·
[Connect an agent](#connect-an-ai-agent) ·
[Build from source](#build-from-source) ·
[Discord](https://discord.com/invite/Yb9h4XGbWN)

<br>

<img src="assets/dashboard.gif" width="900" alt="Dashboard with a lane for every project and its distance to the finish line">

</div>

<br>

## Why

Starting projects is easy. Finishing them is not. GH Finishline Tracker gives every project a
**finish line** (one sentence that says what "done" means) and a **finish score** that weighs
value, progress, remaining effort and complexity. Projects are ranked by priority and then by
that score, so the answer to "what should I work on today?" is on the first screen.

- **Native desktop app for Windows, Linux and macOS**, written in Rust. No browser inside: it starts at once and stays smooth with thousands of tasks.
- **No account, no cloud, no telemetry.** It works fully offline.
- **Portable.** One program file and a settings folder next to it. Nothing is installed.

## Features

### Tasks as a board, a list or a calendar

Drag cards between columns, filter by project or priority, and switch views at any time. Every
card is a Markdown file, and each change is written to disk at once.

<p align="center">
  <img src="assets/board.gif" width="900" alt="Dragging task cards across the board, then switching to the list and the calendar">
</p>

### AI agents that work in your workspace

Claude Code, Codex or any other MCP client can read your projects, create and update tasks and
write reports. You see every call as it happens, and you decide which repositories an agent may
read.

<p align="center">
  <img src="assets/agent.gif" width="900" alt="Agent calls appear in live activity, then the new tasks show up on the board">
</p>

### Several agents at once, without stepping on each other

Run several agents or subagents on one workspace. Each asks for the next ready task and claims
it, so no two work on the same card; another agent cannot change a task it does not hold. Finished
work goes to Review for you to check, and every call is written to the agent logs of the day.

<p align="center">
  <img src="assets/agents.gif" width="900" alt="Claude, Codex and Cursor each take a task, move it to In progress and then to Review, and their calls appear in live activity">
</p>

### Everything one shortcut away

Press <kbd>Ctrl</kbd> <kbd>K</kbd> to find a project, task or document, or to run a command.

<p align="center">
  <img src="assets/palette.gif" width="900" alt="Finding a project in the command palette and opening it">
</p>

### What your projects cost and earn

Track subscriptions, one-off expenses and income per project and see them by month and by category. Amounts in
different currencies are combined only with exchange rates that you set.

<p align="center">
  <img src="assets/money.gif" width="900" alt="Income and expenses by month and by category">
</p>

### Anonymous mode for streams and screenshots

Mark the projects you want to keep private, then switch the mode on. Their names, tasks,
repositories, documents and reports are blurred everywhere until you switch it off.

<p align="center">
  <img src="assets/anonymous.gif" width="900" alt="Hiding a project, switching anonymous mode on and off">
</p>

### Only the sections you use

Not every workspace needs every screen. Untick a section in Settings and it leaves the sidebar;
its records stay on disk, and you can bring it back at any time. The choice is saved in the
workspace, so each workspace has its own set.

<p align="center">
  <img src="assets/sidebar.gif" width="900" alt="Hiding sidebar sections in settings and bringing them back">
</p>

### Thirteen themes

Dark and light, plus Midnight, Arctic, Forest, Mocha, Plum, Terminal, High contrast, Sky, Mint,
Sepia and Blossom.

<p align="center">
  <img src="assets/themes.gif" width="900" alt="Switching between theme presets in settings">
</p>

### Five languages

English, Russian, German, French and Spanish. Switch with the button in the title bar; the whole
window changes at once. Your files and everything agents read stay as they are.

### Also included

- **Repositories:** link local Git repositories to a project and see their status and history.
- **Docs and reports** in Markdown, inside the workspace.
- **Git sync** for the workspace folder.
- **Command line:** every agent tool is also a command for scripts.
- **Icons and folders for tasks:** mark a task with an icon, and keep related tasks in a folder
  that opens on the board.
- **Tray and notices:** keep the program in the tray and let it tell you about tasks that are
  due, payments that are close and reports from agents.

## Your data stays yours

| | |
|---|---|
| **Plain files** | A workspace is a folder of Markdown files with YAML frontmatter. There is no database. Edit the files in any editor, open the folder in Obsidian, or sync it with Git. |
| **Your edits survive** | The app changes frontmatter key by key. Unknown fields, comments and the Markdown body stay exactly as you wrote them. |
| **Safe writes** | Every write is atomic, and the app refuses to overwrite a file that changed since it was read. |
| **Portable** | Settings live in a `gh-finishline-data` folder next to the program. Nothing is written to AppData, and no browser cache is kept between runs. |
| **Offline** | The only network calls are the ones you start yourself: Git remotes and the update check. |
| **Updates itself** | The button in the title bar checks for a new version, downloads it into a `download` folder next to the program and replaces the program when you restart. Nothing is checked in the background. |

## Install

Windows 10 or 11, Linux x64 (experimental) or macOS 11 and newer (experimental) is required.

1. Download the portable build from [Releases](https://github.com/ghostWDFR/GH-Finishline-Tracker/releases) and unpack it anywhere.
2. Run the program: `GH Finishline Tracker` on Windows, `gh-finishline-tracker` on Linux, `GH Finishline Tracker.app` on macOS. There is no installer.
3. On first start, create a workspace (a folder for your data) or open an existing one.

Keep the program and the `gh-finishline-data` folder together. It needs a graphics
driver with OpenGL and nothing else; for Linux and macOS see `README.txt` in the archive. Git is optional: it is used for repository history and workspace sync.

> [!NOTE]
> The Windows build is not code-signed, so Windows SmartScreen may show a warning on first start. The macOS build is not signed with a
> developer certificate: move the program to a folder of your own, then allow it in System Settings, Privacy & Security.
> Choose **More info**, then **Run anyway**.

## Connect an AI agent

Open **Agents** in the app and copy the address or the ready-made command for your client.

The simplest way is STDIO: the client starts the program itself, the app window does not have
to be open and no server listens anywhere:

```bash
claude mcp add --scope user finishline -- "path/to/GH Finishline Tracker" --mcp-stdio
```

The HTTP server is off until you press **Start server** on the Agents page. It then listens on
`http://127.0.0.1:7419/mcp` while the app is open (you can change the port) and answers only
requests that carry your access token. The Agents page shows the token and puts it into the
commands it offers:

```bash
claude mcp add --transport http --scope user finishline http://127.0.0.1:7419/mcp --header "Authorization: Bearer <token>"
```

For other clients, use a generic `.mcp.json`:

```json
{ "mcpServers": { "finishline": { "type": "http", "url": "http://127.0.0.1:7419/mcp", "headers": { "Authorization": "Bearer <token>" } } } }
```

### What agents can and cannot do

| | |
|---|---|
| **Workspace records** | Agents create and edit them through validated tools, with the same safe writes as the app. |
| **Repositories** | Read-only, and only after you link a repository to a project and switch on **Agents: read-only** for it. Nothing is shared by default, and agents cannot grant themselves access. |
| **Secrets** | `.git` internals, `.env` files, keys and credentials are never returned. |
| **Network** | The HTTP server is off by default. When you start it, it binds to `127.0.0.1` only, asks for your access token and rejects requests from other origins. |

## Command line

Every MCP tool is also a command, so scripts need no MCP client and no running app:

```bash
"GH Finishline Tracker" --cli help              # list of commands
"GH Finishline Tracker" --cli help create_task  # options of one command
"GH Finishline Tracker" --cli list_projects --workspace "path/to/workspace"
```

On Linux the program is called `gh-finishline-tracker`. Results are printed as JSON. Without `--workspace`, the last workspace opened in the app is used.

## Build from source

You need a stable Rust toolchain, and on Windows the Microsoft C++ Build Tools.

```bash
cd src-tauri
cargo run               # run it
cargo build --release   # the program is written to target/release/
```

Checks before a commit:

```bash
cargo test
```

<details>
<summary>Project structure</summary>

```
src-tauri/     the program
  assets/      fonts and the list of third-party licenses
  locales/     translations of the interface
  src/
    ui/             the interface: store, themes, parts, one file per page
    workspace.rs    reading and writing records
    frontmatter.rs  line-preserving frontmatter edits
    schema.rs       record types and allowed values
    finance.rs      subscription, income and expense math
    git.rs, repo.rs Git queries and the read-only repository sandbox
    mcp/            MCP server: HTTP and STDIO
    cli.rs          MCP tools as commands
```

</details>

## Community

The author also runs GH Games, a game development studio. Its Discord server is one more place
to say hello and see what else we make: [join the community](https://discord.com/invite/Yb9h4XGbWN).

Found a bug? [Open an issue](https://github.com/ghostWDFR/GH-Finishline-Tracker/issues), so it
does not get lost in chat. If the program helps you, you can
[support it on itch.io](https://ghostwdfr.itch.io/gh-finishline-tracker).

## Star History

<a href="https://www.star-history.com/?repos=ghostwdfr%2Fgh-finishline-tracker&type=date&legend=top-left">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=ghostwdfr/gh-finishline-tracker&type=date&theme=dark&legend=top-left" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=ghostwdfr/gh-finishline-tracker&type=date&legend=top-left" />
   <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=ghostwdfr/gh-finishline-tracker&type=date&legend=top-left" />
 </picture>
</a>

## License

The source code is published so that you can check what the app does. It is source-available,
not open source: you may read the code, build it for your own use and use the official releases,
but you may not redistribute it, modify it or reuse it in other projects. See [LICENSE](LICENSE).

The program is provided as is, without warranty. It includes components by other authors, each
under its own license: see [third-party-licenses](third-party-licenses/README.md), or
Settings → About → Licenses in the program.

<div align="center">
<sub>Made by <a href="https://github.com/ghostWDFR">ghostWDFR</a></sub>
</div>
