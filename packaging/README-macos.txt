GH Finishline Tracker v{version} (macOS, portable)
================================================

The macOS build is experimental: it is built and packed automatically and has
had far less testing than the Windows build. It runs on Macs with Apple silicon
and with Intel processors, macOS 11 or newer.

No installer, no account, works offline.

First start
- Move "GH Finishline Tracker" in Finder to a folder of your own, such as
  Applications or your home folder. Do not skip this: macOS starts a program
  that was never moved from a temporary folder, where it cannot keep settings.
- The program is not signed with an Apple developer certificate, so macOS
  refuses the first start. Open it once, close the message, then choose
  "Open Anyway" in System Settings, Privacy & Security. Or run in Terminal:
    xattr -dr com.apple.quarantine "GH Finishline Tracker.app"

- On first start create a workspace (a folder for your data) or open one you
  made before. All data is stored there as Markdown files that you can edit in
  any text editor.
- Settings are kept in a "gh-finishline-data" folder next to the program.
  Keep the program and that folder together.
- Git is optional: it is used for repository history and workspace sync.
- Shortcuts work with both Ctrl and Command.
- "Keep running in the tray" is not available on macOS yet.

Connect an AI agent (Claude Code, Codex, any MCP client):
  open "Agents" in the app and copy the address http://127.0.0.1:7419/mcp
  or the ready-made command. STDIO mode, which works without the window open:
  "GH Finishline Tracker.app/Contents/MacOS/gh-finishline-tracker" --mcp-stdio

Agents can edit workspace records. Your project repositories are readable
only when you switch on "Agents: read-only" for them, and they are never modified.

The program is provided as is, without warranty; see LICENSE.txt for the terms.
It includes components by other authors: their licenses are in the
"third-party-licenses" folder and in the program under Settings, About, Licenses.

License: see LICENSE.txt. Source code: https://github.com/ghostWDFR/GH-Finishline-Tracker
