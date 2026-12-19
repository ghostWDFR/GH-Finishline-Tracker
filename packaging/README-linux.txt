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
- Runs on 64-bit x86 distributions with glibc 2.35 or newer and WebKitGTK 4.1:
  Ubuntu 22.04 and newer, Debian 12 and newer, Fedora 36 and newer, Linux Mint 21
  and newer, Arch Linux and others.

If the program does not start, run it from a terminal to see why:
  ./gh-finishline-tracker
- "libwebkit2gtk-4.1.so.0: cannot open shared object file": install WebKitGTK 4.1
  (on Fedora: sudo dnf install webkit2gtk4.1; on Debian and Ubuntu:
  sudo apt install libwebkit2gtk-4.1-0).
- A blank window or errors about EGL, GBM or the GPU, often in a virtual
  machine: try  WEBKIT_DISABLE_COMPOSITING_MODE=1 ./gh-finishline-tracker
  or switch on 3D acceleration for the virtual machine.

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
