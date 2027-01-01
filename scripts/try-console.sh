#!/bin/bash
# A fresh local workspace, separate from configured services and Docker.
set -euo pipefail
umask 077
unset RBAY_SITE RBAY_TOKEN RBAY_FILES_ROOT RBAY_FILES_WRITE RBAY_DOCKER RBAY_MANAGE RBAY_SERVICES_FILE RBAY_WEB
cd "$(dirname "$0")"
if [[ -x ./rbay-agent ]]; then
    agent="$PWD/rbay-agent"
else
    cd ..
    export PATH="$HOME/.cargo/bin:$PATH"
    cargo build --locked --manifest-path agent/Cargo.toml --bin rbay-agent
    agent="$PWD/agent/target/debug/rbay-agent"
    mkdir -p target
    cd target
fi
export RBAY_PORT="${RBAY_PORT:-18791}"
[[ "$RBAY_PORT" =~ ^[1-9][0-9]{0,4}$ ]] && (( RBAY_PORT <= 65535 )) || { echo '端口无效' >&2; exit 2; }
printf 'RBay · 本机控制台试用。只允许读写这次新建的演示目录，不连接 Docker。\n'
IFS= read -rs -p '请自定本次登录令牌（至少 24 个 ASCII 字符，无空格，输入不回显）：' RBAY_TOKEN
printf '\n'
if ! [[ ${#RBAY_TOKEN} -ge 24 && ${#RBAY_TOKEN} -le 1024 ]]; then
    echo '令牌长度应为 24 至 1024 个字符。' >&2
    exit 2
fi
demo=$(mktemp -d "$PWD/RBay-Demo.XXXXXXXX")
mkdir -p "$demo"/{site,team/Documents,team/Public,archive}
RBAY_SITE="$demo/site"
cat >"$RBAY_SITE/pools.json" <<'JSON'
[
  {"id":"team","name":"Team","path":"team","writable":true,"shared":"Public"},
  {"id":"archive","name":"Archive","path":"archive"}
]
JSON
printf 'RBay\n' >"$demo/team/Documents/Hello.txt"
printf 'RBay · Archive\n' >"$demo/archive/Archive.txt"
printf '演示目录（退出后保留）：%s\nTeam 可读写，Archive 只读；共享配置只供预览。\n' "$demo"
printf '看到 listening 后，打开 http://127.0.0.1:%s/console/ ，输入刚才的令牌。按 Ctrl+C 停止。\n' "$RBAY_PORT"
export RBAY_TOKEN RBAY_SITE RBAY_WEB=1 RBAY_FILES_WRITE=1
exec "$agent"
