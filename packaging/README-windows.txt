GH Finishline Tracker v{version} (Windows, portable)
================================================

Run "GH Finishline Tracker.exe". No installer, no account, works offline.

- On first start create a workspace (a folder for your data) or open one you
  made before. All data is stored there as Markdown files that you can edit in
  any text editor.
- Settings are kept in the "gh-finishline-data" folder next to the exe.
  Nothing is written to AppData, and no browser cache is kept between runs.
  Keep the exe and that folder together.
- Requires Microsoft Edge WebView2 Runtime (included in Windows 10/11) and Git
  (optional: needed for repository history and workspace sync).
- The exe is not code-signed. If Windows SmartScreen shows a warning on first
  start, choose "More info", then "Run anyway".

Connect an AI agent (Claude Code, Codex, any MCP client):
  open "Agents" in the app and copy the address http://127.0.0.1:7419/mcp
  or the ready-made command. STDIO mode, which works without the window open:
  "GH Finishline Tracker.exe" --mcp-stdio

Agents can edit workspace records. Your project repositories are readable
only when you switch on "Agents: read-only" for them, and they are never modified.

The program is provided as is, without warranty; see LICENSE.txt for the terms.
It includes components by other authors: their licenses are in the
"third-party-licenses" folder and in the program under Settings, About, Licenses.

License: see LICENSE.txt. Source code: https://github.com/ghostWDFR/GH-Finishline-Tracker
