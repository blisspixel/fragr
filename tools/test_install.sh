#!/usr/bin/env bash
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export HOME="$tmp/Player One"
case "$(uname -s)" in
  Darwin) platform=macos-universal; root="$HOME/Applications/Fragr"; bin='Local Exception.app/Contents/MacOS'; game='Local Exception' ;;
  Linux) platform=linux-x86_64; root="$HOME/.local/share/fragr"; bin=.; game=localexception.x86_64 ;;
  *) exit 1 ;;
esac
package=localexception-v1.2.3-$platform
mkdir -p "$tmp/$package/$bin"
for file in "$game" localexception-server localexception-agent-adapter; do
  printf 'fixture\n' > "$tmp/$package/$bin/$file"
  chmod +x "$tmp/$package/$bin/$file"
done
(cd "$tmp"; zip -qr "$package.zip" "$package"; shasum -a 256 "$package.zip" > SHA256SUMS.txt)
cp "$tmp/$package.zip" "$tmp/good"
echo broken >> "$tmp/$package.zip"
if bash install.sh "$tmp"; then exit 1; fi
test ! -e "$root/current"
mv "$tmp/good" "$tmp/$package.zip"
bash install.sh "$tmp"
bash install.sh "$tmp"
for file in "$game" localexception-server localexception-agent-adapter; do
  test -x "$root/current/$bin/$file"
done
cat "$tmp/SHA256SUMS.txt" > "$tmp/duplicate"
cat "$tmp/duplicate" >> "$tmp/SHA256SUMS.txt"
if bash install.sh "$tmp"; then exit 1; fi
test -x "$root/current/$bin/$game"
echo 'install.sh PASS'
