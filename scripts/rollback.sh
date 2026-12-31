#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../dist"
app=/Applications/RBay.app
dest="$HOME/.Trash/RBay-$(date +%Y%m%d-%H%M%S).app"
case "${1:-}" in
  --test)
    app=rollback-test/Applications/RBay.app
    dest=rollback-test/Trash/RBay.app
    ;;
  '') if pgrep -x RBay >/dev/null; then echo '请先退出 RBay。' >&2; exit 1; fi ;;
  *) echo 'Usage: scripts/rollback.sh [--test]' >&2; exit 2 ;;
esac
if [[ ! -e "$app" && ! -L "$app" ]]; then echo 'ABSENT'; exit 0; fi
[[ -d RBay.app && ! -L RBay.app && -d "$app" && ! -L "$app" && ! -e "$dest" && ! -L "$dest" ]]
[[ "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" == app.rbay.monitor ]]
codesign --verify --strict "$app"
diff -qr RBay.app "$app" >/dev/null || { echo '应用版本或文件已变更，原样保留。' >&2; exit 1; }
mv -n "$app" "$dest"
test ! -e "$app" && test -x "$dest/Contents/MacOS/RBay"
echo 'ABSENT'
