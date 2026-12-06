# GH Finishline Tracker

A local-first desktop workspace for developers who juggle several projects. It keeps projects,
tasks, subscriptions, income, docs and reports as plain Markdown files with YAML frontmatter and
helps you decide which project to push over the finish line.

AI agents (Claude Code, Codex, any MCP client) connect over a local MCP server. They can edit
workspace records and read your project repositories, but only the ones you share, and only
read-only.

## Features

- **Dashboard** with a finish score for every project, so you can see what is closest to done.
- **Tasks** as a board, a list or a calendar, with drag and drop.
- **Projects and repositories:** link local Git repositories to a project and see their history.
- **Subscriptions and income:** recurring costs and earnings per project. Currencies are never
  mixed without exchange rates.
- **Docs and reports** written in Markdown inside the workspace.
- **Command palette** for quick navigation and actions.
- **MCP server and CLI:** the same tools for AI agents and for scripts.

## How it stores data

- **Your files are the source of truth.** A workspace is a folder of Markdown files. There is no
  database, no account and no cloud. You can edit the files in any editor or sync them with Git.
- **Your edits are preserved.** The app changes frontmatter key by key, so unknown fields,
  comments and the Markdown body stay as you wrote them.
- **Portable.** One exe plus a `gh-finishline-data` folder with settings next to it. Nothing is
  written to AppData, and no WebView cache is kept between runs.
- **Offline.** The only network calls are Git remotes that you trigger yourself. No telemetry.

## Install

Windows 10 or 11 is required.

1. Download the portable build from the Releases page and unpack it anywhere.
2. Run `GH Finishline Tracker.exe`. There is no installer.
3. On first start, create a workspace (a folder for your data) or open an existing one.

Keep the exe and the `gh-finishline-data` folder together. The app needs Microsoft Edge WebView2
Runtime, which is included in Windows 10 and 11. Git is optional: it is used for repository
history and workspace sync.

## Connect an AI agent

Open **Agents** in the app and copy the address or the ready-made command for your client.

While the app is open, the server listens on `http://127.0.0.1:7419/mcp` (you can change the
port on the Agents page):

```bash
claude mcp add --transport http --scope user finishline http://127.0.0.1:7419/mcp
```

STDIO mode works without the app window:

```bash
claude mcp add --scope user finishline -- "path/to/GH Finishline Tracker.exe" --mcp-stdio
```

For other clients, use a generic `.mcp.json`:

```json
{ "mcpServers": { "finishline": { "type": "http", "url": "http://127.0.0.1:7419/mcp" } } }
```

### What agents can do

- **Workspace records:** agents create and edit them through validated tools. Writes are atomic,
  and a tool refuses to overwrite a file that changed since the agent read it.
- **Repositories:** read-only, and only after you link the repository to a project and switch on
  **Agents: read-only** for it in the app. Agents cannot grant themselves access.
- **Secrets:** `.git` internals, `.env` files, keys and credentials are never returned.
- **Network:** the server binds to `127.0.0.1` only and rejects requests from other origins.

## Command line

Every MCP tool is also a command, so scripts need no MCP client and no running app:

```bash
"GH Finishline Tracker.exe" --cli help              # list of commands
"GH Finishline Tracker.exe" --cli help create_task  # options of one command
"GH Finishline Tracker.exe" --cli list_projects --workspace "path/to/workspace"
```

Results are printed as JSON. Without `--workspace`, the last workspace opened in the app is used.

## Build from source

You need Node.js 24, pnpm 10, a stable Rust toolchain and Microsoft C++ Build Tools.

```bash
pnpm install
pnpm tauri dev                 # run with hot reload
pnpm tauri build --no-bundle   # src-tauri/target/release/GH Finishline Tracker.exe
```

Checks before a commit:

```bash
pnpm typecheck
cd src-tauri && cargo test
```

## Project structure

```
src/           React + TypeScript UI (Vite, Tailwind)
  lib/         Tauri command wrappers, state store
  components/  shell, UI primitives, editors
  views/       one file per screen
src-tauri/     Rust core (Tauri 2)
  src/
    workspace.rs    reading and writing records
    frontmatter.rs  line-preserving frontmatter edits
    schema.rs       record types and allowed values
    finance.rs      subscription and income math
    git.rs, repo.rs Git queries and the read-only repository sandbox
    mcp/            MCP server: HTTP and STDIO
    cli.rs          MCP tools as commands
```

## License

The source code is published so that you can check what the app does. It is source-available,
not open source: you may read the code, build it for your own use and use the official releases,
but you may not redistribute it, modify it or reuse it in other projects. See [LICENSE](LICENSE).
