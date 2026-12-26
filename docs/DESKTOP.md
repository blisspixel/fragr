# Fragr: Local Exception desktop packages

[Back to the README](../README.md) | [Release history](../CHANGELOG.md)

## Install, update or roll back

Run the [one-line installer](../README.md#quick-start) as your ordinary user.
On Linux have curl, unzip and sha256sum or shasum installed. Allow space for
both the download and the unpacked game. Use the printed commands to play or
[host](HOSTING.md). No service starts automatically. Run the same command
again to install a newer release. Previous version directories stay available
for rollback. To use a downloaded release, put its ZIP and SHA256SUMS.txt in
one directory and pass that directory to `bash install.sh` or
`.\install.ps1`. Checksums catch damage in transit. The script and checksums
both rely on the repository publisher. Platform signing limitations still apply.

On a repeat install the installer rechecks the client, server and adapter
against local SHA-256 receipts. On macOS it also checks the app manifest
and game data. The first check of an older install needs its ZIP again to
create those receipts. If verification fails, close the game and server,
move the indicated version directory aside and rerun the installer. Keep
the old directory until the new copy starts. The installer leaves existing
files alone when the check fails. A local receipt can detect accidental
changes. Anyone who can replace both the files and their receipts can
also change the result of this check.

| System | Play | Server |
|---|---|---|
| Linux x86_64 | `~/.local/share/fragr/current/localexception.x86_64` | `localexception-server` beside it |
| Linux ARM64 | `~/.local/share/fragr/current/localexception.arm64` | `localexception-server` beside it |
| macOS | `~/Applications/Fragr/current/Local Exception.app` | `Contents/MacOS/localexception-server` inside the app |
| Windows x64 | `%LOCALAPPDATA%\Fragr\<tag>\localexception.exe` | `localexception-server.exe` beside it |

On Steam Deck or Steam Machine, open Konsole in Desktop Mode and run the Linux
command. In Steam choose **Add a Non-Steam Game**, browse to the Linux client
(Ctrl+H shows hidden directories) and keep `current` in both the shortcut target
and its working directory so updates follow the link. Leave forced Proton off.
Return to Gaming Mode, select the matching [graphics target](GRAPHICS.md)
and run the benchmark while the device is on its usual power profile.
This is a native Linux shortcut. Steam hardware verification remains open.

Tagged releases attach four archives and `SHA256SUMS.txt` on the
[releases page](https://github.com/blisspixel/fragr/releases):
`localexception-<tag>-windows-x86_64.zip`, `localexception-<tag>-linux-x86_64.zip`,
`localexception-<tag>-linux-arm64.zip`, and
`localexception-<tag>-macos-universal.zip`. Releases through v0.99.65 have no
Linux ARM64 archive. Keep the extracted game and bundled
`localexception-server` together. Current releases also include the
matching `localexception-agent-adapter` for MCP clients, beside the server (macOS:
`Local Exception.app/Contents/MacOS`). If an older release lacks the adapter,
update to the latest desktop package. Use an absolute executable path in saved MCP
configurations; see the [adapter setup](../agent-adapter/README.md). Each package includes licenses for the game, Godot,
fonts and linked Rust crates. The radio library makes the packages large.

A client that speaks an older gameplay or geometry version than the server
is shown `https://github.com/blisspixel/fragr/releases/latest` and asked to
check the archive against `SHA256SUMS.txt`. Join itself does not download
anything. On the join page, that client can choose to install the latest
published archive for this computer, check it against `SHA256SUMS.txt`, and
rejoin the same host. A mismatch is not started. The editor and a source
checkout are left in place, and the latest tag is not treated as proof that
it speaks the server's version.

| Platform | Start | First-open note |
|---|---|---|
| Windows | `localexception.exe` | The executable is unsigned; Windows may ask you to choose **More info > Run anyway**. |
| Linux x86_64 | `./localexception.x86_64` | Requires glibc 2.35 or newer. |
| Linux ARM64 | `./localexception.arm64` | Requires glibc 2.35 or newer. |
| macOS, Apple Silicon or Intel | Open `Local Exception.app` | The app is ad-hoc signed but not notarized. Use **Open Anyway** in System Settings, Privacy and Security after the first blocked open. |

The game window and desktop package metadata use **Fragr: Local Exception**.
The filenames above keep existing install commands and updates working. Saves
and settings continue to use the `localexception` user data directory.

On macOS you can also remove the downloaded-file quarantine flag from an
archive you trust with `xattr -dr com.apple.quarantine 'Local Exception.app'`.

### Verify a download

For releases with build provenance, GitHub CLI can verify that the downloaded
archive and checksum file came from this repository's release workflow at the
tagged commit. Releases through v0.99.34 provide checksums only. In a fresh
directory, set `tag` to the release you want and select your platform:

```bash
repo=blisspixel/fragr
archive="localexception-${tag:?Set tag to the release name}-linux-x86_64.zip"
gh release download "$tag" --repo "$repo" --pattern "$archive" --pattern SHA256SUMS.txt
commit=$(gh api "repos/$repo/commits/$tag" --jq .sha)
for file in "$archive" SHA256SUMS.txt; do
  gh attestation verify "$file" --repo "$repo" \
    --signer-workflow "$repo/.github/workflows/release.yml" \
    --source-ref "refs/tags/$tag" --source-digest "$commit" || exit 1
done
```

Independently check the archive's SHA-256 digest against its line in
`SHA256SUMS.txt`. Linux and Windows Git Bash can run
`sha256sum --check --ignore-missing SHA256SUMS.txt` in that directory.
On macOS, run `shasum -a 256 "$archive"` and compare the digest.

Single Player launches the bundled campaign server. **Multiplayer > Run a match** uses the same
bundled executable for all six [host modes](PLAYING.md#choose-a-game). The menu keeps the match
alive while you watch, leave a fighter seat or return to the menu. Use
**Stop server** to end it; closing the app also ends its owned match.
Older releases connect to a separately started server. Multiplayer Join and
arena practice can still use a dedicated server, usually on port 6767.
See [hosting](HOSTING.md) for LAN invitations and dedicated commands.

## Check an installation

The packaged client accepts `localexception.exe --headless -- --check-install` on
Windows, `./localexception.x86_64 --headless -- --check-install` on Linux (`localexception.arm64` on ARM64), or
`'Local Exception.app/Contents/MacOS/Local Exception' --headless -- --check-install` on macOS.
It checks exported resources, finds the bundled server, reads its campaign run
preview and starts TDM then 5v5 Sabotage through the actual desktop Host path.
Each preset must supply strict readiness and a matching validated spectator map
and snapshot, then retire its owned native process after Stop. It prints PASS
or FAIL. The package workflow runs it after unpacking each archive. It is a headless check;
it does not establish a playable boot on every clean desktop. The
[release plan](plans/desktop-release.md) records the remaining platform
evidence.

## Build an export from source

Install Godot 4.8-stable with matching export templates (verify the official
4.8-stable archive with `tools/check_godot_archive.sh` against
`tools/godot/SHA512-SUMS.txt`; `tools/solo_scrap.sh` resolves `GODOT_BIN`, then
`godot` or `Godot_v4.8-stable_linux.x86_64` on `PATH`). From the repository
root:

```bash
cargo build -p localexception-server -p localexception-agent-adapter --release --locked
mkdir -p builds/windows builds/macos builds/linux builds/linux-arm64
godot --headless --path client --export-release "Windows Desktop" ../builds/windows/localexception.exe
godot --headless --path client --export-release "macOS" ../builds/macos/localexception.zip
godot --headless --path client --export-release "Linux/X11" ../builds/linux/localexception.x86_64
godot --headless --path client --export-release "Linux ARM64" ../builds/linux-arm64/localexception.arm64
```

These presets export the client only. Put the matching `localexception-server` and `localexception-agent-adapter`
executables beside the Windows or Linux game. A macOS app looks for the server
inside `Contents/MacOS` and needs signing again after it is changed. Godot
exports `Fragr- Local Exception.app` inside the source-build ZIP. Release
packaging restores the installed path `Local Exception.app` before signing. A source
checkout also searches `target/release` and `target/debug`. The tag packaging
workflow assembles and smokes these parts together.

The game icon is baked from `tools/bake_icon.gd`:

```bash
godot --headless --path client --script ../tools/bake_icon.gd
```

The authoritative package process is
[`.github/workflows/release.yml`](../.github/workflows/release.yml). The
[playing guide](PLAYING.md) covers controls, campaign saves and settings.
