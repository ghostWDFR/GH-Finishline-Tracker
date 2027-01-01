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
- Draws its window with OpenGL, which every desktop with a graphics driver has.
  No browser component is needed. Git is optional: it is used for repository
  history and workspace sync.
- To have the program in the applications menu, run ./add-to-menu.sh once
  (./add-to-menu.sh --remove takes it out). On GNOME this also gives the window
  its icon.
- "Keep running in the tray" (Settings) needs a desktop that shows tray icons.
  GNOME needs the extension "AppIndicator and KStatusNotifierItem Support".
- Runs on 64-bit x86 distributions with glibc 2.35 or newer: Ubuntu 22.04 and
  newer, Debian 12 and newer, Fedora 36 and newer, Linux Mint 21 and newer,
  Arch Linux and others.

If the program does not start, run it from a terminal to see why:
  ./gh-finishline-tracker
- Errors about OpenGL, EGL or GLX, often in a virtual machine: switch on 3D
  acceleration for the virtual machine, or install the Mesa drivers.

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
