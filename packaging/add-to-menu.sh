#!/bin/sh
# Adds GH Finishline Tracker to the applications menu of your desktop, or takes it out again:
#   ./add-to-menu.sh
#   ./add-to-menu.sh --remove
# The program works without it. It writes one file, named below, and nothing else.
set -e
here=$(cd "$(dirname "$0")" && pwd)
entry="${XDG_DATA_HOME:-$HOME/.local/share}/applications/gh-finishline-tracker.desktop"

if [ "$1" = "--remove" ]; then
  rm -f "$entry"
  echo "Removed $entry"
  exit 0
fi

# In a quoted command of a desktop file these characters need a backslash, and the backslash its own.
program=$(printf '%s' "$here/gh-finishline-tracker" | sed -e 's/[\\"`$]/\\\\&/g' -e 's/%/%%/g')
icon=$(printf '%s' "$here/gh-finishline-tracker.png" | sed 's/\\/\\\\/g')
mkdir -p "$(dirname "$entry")"
cat > "$entry" <<END
[Desktop Entry]
Type=Application
Name=GH Finishline Tracker
Comment=Projects, tasks and notes in plain files
Exec="$program"
Icon=$icon
Terminal=false
Categories=Office;ProjectManagement;
StartupWMClass=gh-finishline-tracker
END
echo "Added $entry"
echo "Run this again after you move the folder."
