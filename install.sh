#!/usr/bin/env bash
# Install one matched release for the current user. Optional argument: a
# directory containing a downloaded archive and its SHA256SUMS.txt.
set -euo pipefail
umask 077
fail() { printf 'Fragr install failed: %s\n' "$*" >&2; exit 1; }
[[ $# -le 1 ]] || fail "usage: bash install.sh [download-directory]"
source_dir=${1:-}
case "$(uname -s):$(uname -m)" in
  Linux:x86_64) platform=linux-x86_64; root="$HOME/.local/share/fragr"; client=localexception.x86_64; bin="" ;;
  Darwin:arm64|Darwin:x86_64) platform=macos-universal; root="$HOME/Applications/Fragr"; client='Local Exception.app'; bin="$client/Contents/MacOS" ;;
  *) fail "expected Linux x86_64 or macOS on Intel or Apple Silicon" ;;
esac
mkdir -p "$root"
stage=$(mktemp -d "$root/.install.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
release=https://github.com/blisspixel/fragr/releases
fetch() {
  if [[ -n "$source_dir" ]]; then
    cp "$source_dir/$2" "$stage/$2"
  else
    curl --fail --silent --show-error --location --proto '=https' --output "$stage/$2" "$release/$1/$2"
  fi
}
fetch latest/download SHA256SUMS.txt
# Pin the version before the large download, even if Latest moves.
row=$(awk -v platform="$platform" 'NF == 2 && $2 ~ ("^localexception-v[0-9]+[.][0-9]+[.][0-9]+-" platform "[.]zip$") {print $1, $2}' "$stage/SHA256SUMS.txt")
[[ "$row" =~ ^([a-f0-9]{64})\ (localexception-(v[0-9]+\.[0-9]+\.[0-9]+)-[a-z0-9_-]+\.zip)$ ]] || fail "expected exactly one checksum for $platform"
expected=${BASH_REMATCH[1]}
archive=${BASH_REMATCH[2]}
tag=${BASH_REMATCH[3]}
dest="$root/$tag"
[[ ! -e "$root/current" || -L "$root/current" ]] || fail "current exists and is not an installer link"
if [[ ! -e "$dest" && ! -L "$dest" ]]; then
  echo "Downloading Fragr $tag ($platform)"
  fetch "download/$tag" "$archive"
  if command -v sha256sum >/dev/null; then
    digest=$(sha256sum < "$stage/$archive")
  else
    digest=$(shasum -a 256 < "$stage/$archive")
  fi
  [[ ${digest%% *} == "$expected" ]] || fail "checksum mismatch"
  if [[ "$platform" == macos-universal ]]; then
    ditto -x -k "$stage/$archive" "$stage/files"
  else
    unzip -q "$stage/$archive" -d "$stage/files"
  fi
  payload="$stage/files/${archive%.zip}"
  [[ -e "$payload/$client" && -f "$payload/$bin/localexception-server" && -f "$payload/$bin/localexception-agent-adapter" ]] || fail "incomplete package"
  if [[ "$platform" == macos-universal ]]; then
    [[ -x "$payload/$bin/Local Exception" ]] || fail "missing app executable"
  else
    chmod u+x "$payload/$client"
  fi
  chmod u+x "$payload/$bin/localexception-server" "$payload/$bin/localexception-agent-adapter"
  mkdir "$dest" || fail "another installation started"
  mv "$payload" "$dest/game"
  printf '%s\n' "$expected" > "$dest/archive.sha256"
fi
[[ -f "$dest/archive.sha256" && $(cat "$dest/archive.sha256") == "$expected" && -e "$dest/game/$client" && -x "$dest/game/$bin/localexception-server" && -x "$dest/game/$bin/localexception-agent-adapter" ]] || fail "incomplete or different existing install at $dest"
ln -sfn "$tag/game" "$root/current"
printf 'Fragr %s installed.\nPlay: %s\nServer: %s\n' "$tag" "$root/current/$client" "$root/current/${bin:+$bin/}localexception-server"
