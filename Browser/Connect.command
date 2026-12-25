#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
host="../../Helpers/essay-web-host"

connect_one() {
  local browser="$1" action="${2:-connect}"
  if [[ "$action" == "disconnect" ]]; then
    "$host" --disconnect "$browser"
    echo "Disconnected $browser native helper / 已解除 $browser 原生连接。"
    return
  fi
  "$host" --connect "$browser"
  local sub="chromium"
  [[ "$browser" == "firefox" ]] && sub="firefox"
  local ext="$HOME/Library/Application Support/essay recording/Extension/$sub"
  echo ""
  echo "Native helper connected for $browser. / 已注册 $browser 本机通信程序。"
  echo "Extension folder (permanent, safe to load):"
  echo "  $ext"
}

# Non-interactive mode: Connect.command chrome [connect|disconnect]
if [[ "${1:-}" != "" ]]; then
  target="${1}"
  [[ "$target" == "chrome" || "$target" == "edge" || "$target" == "firefox" ]] || { echo "Usage: $0 [chrome|edge|firefox] [connect|disconnect]"; exit 1; }
  connect_one "$target" "${2:-connect}"
  if [[ "${2:-connect}" == "connect" ]]; then
    case "$target" in
      chrome) open -b com.google.Chrome "chrome://extensions" 2>/dev/null || true ;;
      edge) open -b com.microsoft.edgemac "edge://extensions" 2>/dev/null || true ;;
      firefox) open -b org.mozilla.firefox "about:debugging#/runtime/this-firefox" 2>/dev/null || true ;;
    esac
    open "$HOME/Library/Application Support/essay recording/Extension" 2>/dev/null || true
  fi
  exit 0
fi

echo "essay recording"
echo "1  Chrome    2  Edge    3  Firefox    4  Chrome + Edge 一键全部注册"
read -r "choice?浏览器 / Browser [默认 4 / default 4] "
case "${choice:-4}" in
  1) browsers=(chrome) ;;
  2) browsers=(edge) ;;
  3) browsers=(firefox) ;;
  4) browsers=(chrome edge) ;;
  *) echo "已取消 / Cancelled"; exit 0 ;;
esac
echo "1  连接 / Connect（推荐）    2  断开 / Disconnect"
read -r "action?操作 [默认 1 / default 1] "
act="connect"; [[ "${action:-1}" == "2" ]] && act="disconnect"
for b in "${browsers[@]}"; do
  connect_one "$b" "$act"
done
if [[ "$act" == "connect" ]]; then
  echo ""
  echo "下一步（每个浏览器首次只需做一次）："
  echo "1) 浏览器已打开扩展管理页（若未打开请手动打开 chrome://extensions），开启「开发者模式」。"
  echo "2) 点「加载已解压的扩展程序」，选择上面给出的 Extension/chromium 固定目录。"
  echo "3) 点浏览器工具栏的 essay recording 图标 → 点「一键授权全部目录内 AI 网站」。"
  echo "4) 回到 Essay Recording 权限页点「刷新」，全部就绪后即可开始录制。"
  for b in "${browsers[@]}"; do
    case "$b" in
      chrome) open -b com.google.Chrome "chrome://extensions" 2>/dev/null || true ;;
      edge) open -b com.microsoft.edgemac "edge://extensions" 2>/dev/null || true ;;
      firefox) open -b org.mozilla.firefox "about:debugging#/runtime/this-firefox" 2>/dev/null || true ;;
    esac
  done
  open "$HOME/Library/Application Support/essay recording/Extension" 2>/dev/null || true
fi
echo "完成 / Done"
