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
  Linux:aarch64|Linux:arm64) platform=linux-arm64; root="$HOME/.local/share/fragr"; client=localexception.arm64; bin="" ;;
  Darwin:arm64|Darwin:x86_64) platform=macos-universal; root="$HOME/Applications/Fragr"; client='Local Exception.app'; bin="$client/Contents/MacOS" ;;
  *) fail "expected Linux on x86_64 or ARM64, or macOS on Intel or Apple Silicon" ;;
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
# Check the same fixed payload paths on install and reuse. A receipt is
# data only. Never let its contents choose which files to open.
digest_file() {
  local value
  if command -v sha256sum >/dev/null; then
    value=$(sha256sum < "$1") || return 1
  else
    value=$(shasum -a 256 < "$1") || return 1
  fi
  printf '%s\n' "${value%% *}"
}
check_package() {
  local dir=$1 file
  [[ -d "$dir" && ! -L "$dir" ]] || return 1
  if [[ "$platform" == macos-universal ]]; then
    for file in "$client" "$client/Contents" "$bin" "$client/Contents/Resources"; do
      [[ -d "$dir/$file" && ! -L "$dir/$file" ]] || return 1
    done
    for file in "$client/Contents/Info.plist" "$client/Contents/Resources/Local Exception.pck"; do
      [[ -f "$dir/$file" && -s "$dir/$file" && ! -L "$dir/$file" ]] || return 1
      digest_file "$dir/$file" || return 1
    done
  fi
  for file in "$entry" localexception-server localexception-agent-adapter; do
    local path="$dir/$bin/$file"
    [[ -f "$path" && -s "$path" && ! -L "$path" ]] || return 1
    if [[ "$dir" == "$payload" ]]; then
      chmod u+x "$path" || return 1
    fi
    [[ -x "$path" ]] || return 1
    digest_file "$path" || return 1
  done
}
entry=$client
if [[ "$platform" == macos-universal ]]; then entry="Local Exception"; fi
payload="$stage/files/${archive%.zip}"
damaged="cannot verify $dest. Close Fragr, move that version folder aside and rerun the installer."
existing=false
if [[ -e "$dest" || -L "$dest" ]]; then
  existing=true
  [[ -d "$dest" && ! -L "$dest" && -f "$dest/archive.sha256" && ! -L "$dest/archive.sha256" ]] || fail "$damaged"
  [[ $(cat "$dest/archive.sha256") == "$expected" ]] || fail "$damaged"
  check_package "$dest/game" > "$stage/installed" || fail "$damaged"
fi
if [[ "$existing" == true && ( -e "$dest/files.sha256" || -L "$dest/files.sha256" ) ]]; then
  [[ -f "$dest/files.sha256" && ! -L "$dest/files.sha256" ]] || fail "$damaged"
  cmp -s "$stage/installed" "$dest/files.sha256" || fail "$damaged"
else
  echo "Verifying Fragr $tag ($platform)"
  fetch "download/$tag" "$archive"
  [[ $(digest_file "$stage/$archive") == "$expected" ]] || fail "checksum mismatch"
  if [[ "$platform" == macos-universal ]]; then
    ditto -x -k "$stage/$archive" "$stage/files"
  else
    unzip -q "$stage/$archive" -d "$stage/files"
  fi
  check_package "$payload" > "$stage/files.sha256" || fail "incomplete package"
  if [[ "$existing" == true ]]; then
    # Older installs have only an archive receipt. Compare with a fresh
    # verified copy before recording their first per-file hashes.
    cmp -s "$stage/installed" "$stage/files.sha256" || fail "$damaged"
    mv "$stage/files.sha256" "$dest/files.sha256"
  else
    mkdir "$stage/$tag"
    mv "$payload" "$stage/$tag/game"
    mv "$stage/files.sha256" "$stage/$tag/"
    printf '%s\n' "$expected" > "$stage/$tag/archive.sha256"
    # A competing installer cannot turn the version into a nested folder.
    mv -n "$stage/$tag" "$root/"
    [[ ! -e "$stage/$tag" && -d "$dest/game" ]] || fail "another installation started"
  fi
fi
ln -s "$tag/game" "$stage/current"
if [[ "$platform" == macos-universal ]]; then
  mv -fh "$stage/current" "$root/current"
  printf 'Fragr %s ready.\nPlay: open %q\n' "$tag" "$root/current/$client"
else
  mv -fT "$stage/current" "$root/current"
  printf 'Fragr %s ready.\nPlay: %q\n' "$tag" "$root/current/$client"
fi
printf 'Server: %q\n' "$root/current/${bin:+$bin/}localexception-server"
