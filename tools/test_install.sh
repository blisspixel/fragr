#!/usr/bin/env bash
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export HOME="$tmp/Player One"
case "$(uname -s)" in
  Darwin) platform=macos-universal; root="$HOME/Applications/Fragr"; bin='Local Exception.app/Contents/MacOS'; game='Local Exception' ;;
  Linux)
    case "$(uname -m)" in aarch64|arm64) arch=arm64 ;; *) arch=x86_64 ;; esac
    platform=linux-$arch; root="$HOME/.local/share/fragr"; bin=.; game=localexception.$arch ;;
  *) exit 1 ;;
esac
package=localexception-v1.2.3-$platform
mkdir -p "$tmp/$package/$bin"
if [[ $platform == macos-universal ]]; then
  mkdir -p "$tmp/$package/$bin/../Resources"
  echo fixture > "$tmp/$package/$bin/../Info.plist"
  echo fixture > "$tmp/$package/$bin/../Resources/Local Exception.pck"
fi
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
# Cached verification works without the ZIP. The old archive-only receipt
# must be compared against verified files before it can be upgraded.
mv "$tmp/$package.zip" "$tmp/good"
bash install.sh "$tmp"
mv "$tmp/good" "$tmp/$package.zip"
dest="$root/v1.2.3"
rm "$dest/files.sha256"
bash install.sh "$tmp"
test -s "$dest/files.sha256"
expect_refusal() {
  if bash install.sh "$tmp"; then echo "unexpected installer success" >&2; exit 1; fi
  test "$(readlink "$root/current")" = v1.2.3/game
}
for file in "$game" localexception-server localexception-agent-adapter; do
  installed="$root/current/$bin/$file"
  test -x "$installed"
  mv "$installed" "$tmp/saved"
  ln -s "$tmp/saved" "$installed"
  expect_refusal
  rm "$installed"
  mv "$tmp/saved" "$installed"
  chmod -x "$installed"
  expect_refusal
  chmod +x "$installed"
  cp "$installed" "$tmp/saved"
  printf 'changed\n' >> "$installed"
  expect_refusal
  mv "$tmp/saved" "$installed"
done
if [[ $platform == macos-universal ]]; then
  rm "$dest/game/$bin/../Resources/Local Exception.pck"
  expect_refusal
  cp "$tmp/$package/$bin/../Resources/Local Exception.pck" "$dest/game/$bin/../Resources/"
fi
mv "$dest" "$tmp/elsewhere"
ln -s "$tmp/elsewhere" "$dest"
expect_refusal
rm "$dest"
mv "$tmp/elsewhere" "$dest"
bash install.sh "$tmp"
cat "$tmp/SHA256SUMS.txt" > "$tmp/duplicate"
cat "$tmp/duplicate" >> "$tmp/SHA256SUMS.txt"
if bash install.sh "$tmp"; then exit 1; fi
test -x "$root/current/$bin/$game"
# A valid checksum alone cannot publish an incomplete replacement.
next="localexception-v1.2.4-$platform"
mv "$tmp/$package" "$tmp/$next"
mv "$tmp/$next/$bin/localexception-server" "$tmp/server"
(cd "$tmp"; zip -qr "$next.zip" "$next"; shasum -a 256 "$next.zip" > SHA256SUMS.txt)
expect_refusal
test ! -e "$root/v1.2.4"
mv "$tmp/server" "$tmp/$next/$bin/localexception-server"
(cd "$tmp"; zip -qr "$next.zip" "$next"; shasum -a 256 "$next.zip" > SHA256SUMS.txt)
bash install.sh "$tmp"
test "$(readlink "$root/current")" = v1.2.4/game
test -x "$dest/game/$bin/$game"
test ! -e "$dest/game/current"
echo 'install.sh PASS'
