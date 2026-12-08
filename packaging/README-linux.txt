GH Finishline Tracker v{version} (Linux x64, portable)
================================================

The Linux build is experimental: it is built and packed automatically and has
had far less testing than the Windows build.

Run:
  ./gh-finishline-tracker

No installer, no account, works offline.

- Unpack the folder somewhere you can write to, such as your home folder.
  Settings are kept in a "gh-finishline-data" folder next to the program.
  Keep the program and that folder together.
- On first start create a workspace (a folder for your data) or open one you
  made before. All data is stored there as Markdown files that you can edit in
  any text editor.
- Requires WebKitGTK 4.1 (package "libwebkit2gtk-4.1-0" on Debian and Ubuntu,
  "webkit2gtk4.1" on Fedora) and Git (optional: needed for repository history
  and workspace sync).
- "Keep running in the tray" (Settings) needs a system tray and the library
  libayatana-appindicator3 (package "libayatana-appindicator3-1" on Debian and
  Ubuntu, "libayatana-appindicator-gtk3" on Fedora).

"Open terminal" starts the first terminal it finds. To choose one, set the
TERMINAL environment variable to its command.

Connect an AI agent (Claude Code, Codex, any MCP client):
  open "Agents" in the app and copy the address http://127.0.0.1:7419/mcp
  or the ready-made command. STDIO mode, which works without the window open:
  ./gh-finishline-tracker --mcp-stdio

Agents can edit workspace records. Your project repositories are readable
only when you switch on "Agents: read-only" for them, and they are never modified.

The program is provided as is, without warranty; see LICENSE.txt for the terms.
It includes components by other authors: their licenses are in the
"third-party-licenses" folder and in the program under Settings, About, Licenses.

License: see LICENSE.txt. Source code: https://github.com/ghostWDFR/GH-Finishline-Tracker
