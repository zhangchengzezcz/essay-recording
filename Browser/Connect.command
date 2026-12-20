#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
host="../../Helpers/essay-web-host"
echo "essay recording"
echo "1  Chrome    2  Edge    3  Firefox"
read -r "choice?浏览器 / Browser    "
case "$choice" in
  1) browser=chrome ;;
  2) browser=edge ;;
  3) browser=firefox ;;
  *) exit 0 ;;
esac
echo "1  连接 / Connect    2  断开 / Disconnect"
read -r "choice?仅当前用户 / This user only    "
case "$choice" in
  1) "$host" --connect "$browser" ;;
  2) "$host" --disconnect "$browser" ;;
  *) exit 0 ;;
esac
echo "完成 / Done"
