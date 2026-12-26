#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
set -eu
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
gcc "$here/keys.c" -o "$tmp/keys" -l:libX11.so.6
cp "$here/demo.pdf" "$here/many.pdf" "$tmp/"
printf '#!/bin/sh\necho Sample\n' >"$tmp/kdialog"
chmod +x "$tmp/kdialog"
old=$(realpath "$1")
new=$(realpath "${2:-$here/../nitropdf}")
cd "$tmp"
PATH="$tmp:$PATH" NITRO_HISTORY=0 xvfb-run -a -s '-screen 0 1200x900x24 -noreset -nolisten tcp' python3 -u "$here/compare.py" "$old" "$new"
