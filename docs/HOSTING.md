# Hosting Fragr: Local Exception

[Back to the README](../README.md) | [Home LAN](../infra/docs/HOME-LAN.md) |
[Cheap VPS](../infra/docs/CHEAP-VPS.md) | [Transport](TRANSPORT.md)

The Rust server owns each match. It runs locally without an account, cloud
service or API key. The current game transport is WebSocket JSON over TCP
6767. UDP 6767 is reserved for a later measured transport; opening that port
today does not make gameplay use UDP. The [infrastructure guide](../infra/README.md)
keeps cloud deployment at plan-only status.

## Choosing a starting configuration

For solo practice, keep the desktop host local. For a small LAN, start with
four total fighters and automatic fill so friends can replace bots. Run
the bundled server from its directory, substituting the host's LAN interface
address for loopback only when ready to share.

```sh
./localexception-server --bind 127.0.0.1:6767 --mode tdm --bots 0 --bot-policy auto --fill-target 4 --output log --status-every-s 30
```

On Windows use `.\localexception-server.exe`. Check
`curl -fsS http://127.0.0.1:6767/status` locally. For LAN play use wired
Ethernet where possible and restrict inbound TCP 6767 to the trusted subnet.
Keep the game process away from builds and video encoding. At 20 ticks per
second each tick has 50 ms. Check tick timing and slow clients during a full
round before increasing population. If the host falls behind, reduce bots
and close competing jobs first. For a public host follow the access and
network guidance below before exposing a listener.

## Start a match

In a build containing the desktop Host controls, choose **Multiplayer > Run a match**.
Select **Team Deathmatch** and an arena, or **5v5 Sabotage** on Sector 9.
The current development build also offers **Conquest** on Holdfast Atoll, with
five capture sites, tickets, swimming and shared land, water and air vehicles.
Choose **No bots**, **Fixed bots** or **Automatic fill**, then **Start server**.
Fixed bots keeps the requested bot count, four by default. Automatic fill
targets the total number of fighters, including humans and agents, and makes
room for either by replacing eligible server bots. Watch or Join becomes
available after the bundled server reports readiness. The default is local
to this computer on an available port. Open **Rules, LAN and port**, enable
**Allow players on this LAN** and choose a port to invite another machine;
peers enter your LAN address and that port under Multiplayer > Find / join a
match. The same switch holds mutators and friendly fire, and it opens by
itself when the remembered setup already uses any of them. For free-for-all,
team and flag matches, **Rotate maps** (on by default) moves the match to the
map the podium votes for, and **In rotation** switches each map in or out; the
start map always stays in, every map starts in, a map that cannot host the
mode (capture the flag needs stands) is dimmed with the reason and skipped,
and the choice is kept in the settings file. The app shows its own loopback connection address, not a
detected external address. Existing releases before this increment use the
dedicated command below.

In free-for-all and team deathmatch, turn on **Rotate maps** and choose
**Compact** for a small room (Central Parking, Compliance Yard, Directive 17
and Low Water). Try **Large** with a fuller room (Sector 9, Reclamation
Gulch, Tripoint Works and Holdfast Atoll). **All maps** restores all eight.
Each button edits the switches below it. If your opening map drops out,
the first included map takes its place. Bot counts stay as you set them.
See the [room size comparison](plans/multiplayer-evidence.md#choosing-a-rotation-for-room-size).

Leaving a fighter seat or returning to the menu keeps your server running
for everyone else. **Stop server** explicitly ends the hosted match. Closing
the app also ends its owned server. Campaign saves are separate. A dedicated
process is preferable when the match must continue after the host closes
the game.

```bash
cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767 --bots 4
```

Open the client and choose **Multiplayer**. On another machine, set
`LOCALEXCEPTION_SERVER` to `your-host:6767` before launching. For a LAN match, keep
TCP 6767 inside the network. Trusted friends can use a forwarded TCP 6767
port with the access policy below. The direct `ws://` connection is not
encrypted, and today's ticket flow gives each fighter the shared secret.
A stranger-facing host still needs TLS termination and a server-side ticket
issuer; that public admission path is planned, not shipped. Tailscale is
optional for private tests.

Other examples:

```bash
# Quiet local arena practice without timed round events.
cargo run -p localexception-server --locked -- --bind 127.0.0.1:6767 --bots 0 --no-round-events

# Development island Conquest, ten-minute rounds and eight bots.
cargo run -p localexception-server --locked -- --bind 127.0.0.1:6767 --map 7 --mode conquest --bots 8

# Team deathmatch, Rail Only, first side to 25.
cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767 --bots 6 --mode tdm --mutator rail-only

# Golden Rail with two lives.
cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767 --bots 4 --mutator golden-rail --mutator two-lives

# Development CTF match on Sector 9, first side to three captures.
# Add --map-rotate to include Directive 17 (map 3). Only these two maps have stands.
cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767 --map 4 --mode ctf --capture-limit 3 --bots 6

# Optional ten-seat Sabotage, five per side; four bots leave six seats.
cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767 --map 4 --mode sabotage --sabotage-five-v-five --bots 4

# Duel on Central Parking: two seats, a rule bot in each until people take them.
# Both fighters press fire on the podium for an instant rematch.
cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767 --map 1 --mode duel --bots 0 --bot-policy auto --fill-target 2

# TDM with automatic fill toward eight total fighters.
cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767 --mode tdm --bots 0 --bot-policy auto --fill-target 8

# Bot-filled 5v5, with equal human and external-agent admission priority.
cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767 --map 4 --mode sabotage --sabotage-five-v-five --bots 0 --bot-policy auto --fill-target 10

# Keep the mode, rotate the map: the podium votes on the next one. Holdfast
# Atoll and Low Water stay out of this rotation.
cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767 --bots 4 --mode ffa --map-rotate --map-off holdfast --map-off low-water

# Stay up and rotate maps and modes. Sabotage plays its short match first.
cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767 --bots 4 --playlist
```

Automatic fill is available for plain TDM, Sabotage, Duel (a target of one or two), and Conquest, without mutators. Its target is a desired
population, not an additional admission limit. Spectators do not count, while
reserved reconnect seats do. In a full active Sabotage round, replacement can
wait until the next round if removing a bot would change the outcome or cancel
a committed device or objective action. The refusal says to try next round;
Watch remains available. Ordinary late joiners wait for the next Muster with
the existing round rules. Fixed bots retain their existing seat behavior.

A server started with one mode repeats that show until it stops or the
attached desk queues another. `--playlist` keeps the process up and moves through the
built-in night list when the current show ends. The order is Central Parking
free-for-all, Compliance Yard free-for-all, Directive 17 team deathmatch,
Sector 9 capture the flag, Reclamation Gulch team deathmatch, Directive 17
capture the flag, Tripoint Works free-for-all, and Sector 9 Sabotage. Sabotage
plays its short match, including the half-time side swap, before the list
moves. Free-for-all is first to 10. Team deathmatch is first side to 25. Both
keep the three-minute clock. Capture the flag is first to three captures.
The list has no mutators. A playlist file is later. Two weapon mutators cannot
combine; Golden Rail also cannot combine with Licence to Kill, Shotgun Only
or Fists Only. Invalid combinations fail at startup. A shared arcade server (night-list,
fixed team, capture the flag, Sabotage, Duel, or Conquest) speaks gameplay 70 and geometry 2.
An older or newer client is refused before Welcome. Campaign missions keep
their own floors.
[Multiplayer mode details](plans/multiplayer-modes.md) cover the rule contract.
The night list itself is [night playlist](plans/night-playlist.md).

## Windows package: which program does what

The Windows zip holds three programs in one folder. Keep them together:
the game looks for `localexception-server.exe` beside itself.

| Program | What it starts | What you see | What ends it |
|---|---|---|---|
| `localexception.exe` | The game: menus, campaign, and Multiplayer (watch, join, **Run a match**). | The game window. | Quitting the game. A match started with **Run a match** ends with the game or with **Stop server**. |
| `localexception-server.exe` | A dedicated server. With no options: Central Parking free-for-all, four fixed rule bots, TCP 6767 on every network address. | A console window with the operator overview. There is no game view. | Ctrl-C in that window, or closing the window. |
| `localexception-agent-adapter.exe` | The MCP bridge an agent host starts over stdio. | Nothing useful on its own. | Its agent host. Do not double-click it. |

Double-clicking `localexception-server.exe` serves at once. The bots fight inside the
server process even though nothing is drawn; that is the dedicated server
working, not a hidden game. Watching is a separate, optional step: start
`localexception.exe`, choose **Multiplayer**, enter one of the addresses the server
printed, then **Watch** or **Join**. Leaving a fighter seat, returning to the
menu, or closing the game leaves a dedicated server running for everyone
else. Windows may ask whether `localexception-server.exe` may use the network the
first time it binds every address; allow private networks for a LAN night.

If the window closes as soon as it opens, the server stopped at startup,
usually because another program already holds TCP 6767. Run it from a
terminal to read the one-line reason.

Options need a terminal or a shortcut. In PowerShell, from the unzipped folder:

```powershell
.\localexception-server.exe --console
.\localexception-server.exe --bind 0.0.0.0:6767 --mode tdm --bots 6 --console
.\localexception-server.exe --bind 127.0.0.1:6767 --bots 0 --no-round-events
```

For a shortcut, open its Properties and append options after the quoted
program path in **Target**, for example `--console`.

What each way of leaving does:

| You do this | Effect |
|---|---|
| Ctrl-C, or close the `localexception-server.exe` window | Stops the dedicated server. Everyone connected is disconnected. |
| End the desk's input (Ctrl-Z then Enter on Windows, Ctrl-D elsewhere) | Closes the venue desk only. The match keeps running. |
| L while fighting | Gives up the fighter seat. You keep watching; the server keeps running. |
| Leave in the pause menu, return to the menu, or quit `localexception.exe` | Stops watching. A dedicated server keeps running. A **Run a match** server keeps running until **Stop server** or until the game quits. |
| **Stop server** on the Run a match page, or in the pause menu while watching it | Ends the match that page started. |

## The server terminal

`localexception-server` picks its output with `--output auto|overview|log`. `auto`, the
default, shows the **operator overview** when both its output streams are an
interactive terminal (a double-clicked console window, Windows Terminal, a
shell) and `TERM` is not `dumb`. Anything redirected, piped, run under a
service manager, or in a container without a TTY gets the plain **log**.

The overview prints the unchanged `ready ws://... Ctrl-C stops` line, then a
card:

```text
ready ws://192.168.1.20:6767 Central Parking Free-for-all Ctrl-C stops
localexception dedicated server v0.99.38. No game window: the match runs in this process, and bots fight whether or not anyone watches.
  Match   Central Parking, Free-for-all. Bots: 4 fixed rule bots (--bots). People join beside them.
  Join    LAN     ws://192.168.1.20:6767 answered here; computers on the same network
          overlay ws://100.64.0.7:6767   answered here; only computers on that private overlay
          local   ws://127.0.0.1:6767    answered here; this computer only
          The join page on this network lists this server (UDP 6768 beacon). The beacon is not a join.
          A check from this computer does not prove another computer can connect.
  Admit   Open: no join ticket. Anyone who can reach the port may watch or join. Up to 64 connections, 32 per address; watchers count, bots do not.
  Watch   Start localexception, open Multiplayer and join an address above. Watching and joining are optional.
  Desk    Off. Restart with --console to type status, who, kick, ban, say, stats, shows, next and map here.
  Stop    Ctrl-C, or close this window. Either ends the match for everyone connected.
  Output  Overview. A status line follows every 60 s and when the room changes. Bot frags, pickups and spawns are hidden; --output log prints every event.
+00:00:01 running | Central Parking, Free-for-all, before round 1 | 0 humans, 0 agents, 4 bots, 0 watching | tick warming up | ok
```

Join addresses are grouped by scope: LAN (private 10/8, 172.16/12,
192.168/16), other, overlay (100.64/10, which includes Tailscale), and this
computer. The ready line prefers a LAN address that answered, so an overlay
never displaces it. "Answered here" is a probe from the host itself; the
other computer's network and firewall still decide.

Each status line comes from the same snapshot `GET /status` serves: uptime,
map, mode, round, humans, agents, rule bots, watchers, the last minute's
tick p99 against the 50 ms budget with the count of ticks over it, and
health (`ok` or `degraded` with its reasons). It prints every
`--status-every-s` seconds and whenever the people in the room, the show or
the health changes. Joins, leaves, rounds, warnings and refused connections
still print between status lines, stamped with uptime. Bot frags, pickups,
bot spawns, Host reactions and the self-probe connection lines do not.

`--output log` keeps every event, the module names and the STATUS JSON line,
as before. Routine play-by-play is under the `localexception_server::feed` target and
the startup narrative the card summarises under `localexception_server::startup`;
`RUST_LOG` replaces either default filter, for example
`RUST_LOG=info,localexception_server::feed=info` to see frags in the overview. To keep
a file from Command Prompt: `localexception-server.exe --output log > server.log 2>&1`.
The dedicated server writes no log file of its own.

Colour follows `--color auto|always|never`, `NO_COLOR`, `FORCE_COLOR` and
`TERM=dumb` (#415). Redirected output carries no escape sequences unless
colour is forced. On Windows the server first switches the console to
virtual terminal mode; a console that refuses gets plain text under `auto`.
Nothing repaints the screen or moves the cursor, so a classic console, a
screen reader and a log file all read the same lines. In the classic Windows
console, selecting text pauses the program's output and can stall the
server until the selection ends; Windows Terminal does not do this.

## A night for about 24, and a house of about 64

Rule bots are fighters inside the process. They do not use a connection.
People do, and so does everyone watching. The process accepts 64
connections, and 32 of those may share one address. A household or an
office behind one public address stops at 32. Someone past that needs
another address. Spectators count toward both caps. `GET /status` does
not.

A straight run is 6 m/s. Central Parking, the five-level car park on map 1, is
72 by 56 m and about 16 s corner to corner by its stairs. The other floors,
side to side, are Compliance Yard 110 m (about 18 s), Directive 17 150 m
(about 25 s), Sector 9 200 m (about 33 s), Reclamation Gulch 280 m
(about 47 s), and Tripoint Works 320 m (about 53 s). A handful of
fighters on the longer floors is a walk. The same people on Compliance
Yard, Central Parking, or Directive 17 is a scrap. The map rule sheet keeps
a large battle at 16 to 32 until a map is drawn for it and the tick is
measured. Sixty-four fighters is that later claim. It is not a bot
count in this build.

**About 24 people.** Eight bots keep the floor live when the room is
quiet. People join beside those bots. Twenty-four connections fit, and
connections remain for friends who only watch.

```bash
localexception-server --bind 0.0.0.0:6767 --playlist --bots 8 --status-every-s 60 --ban-list bans.txt
```

On the three shorter floors that room is a full scrap once people join.
On Sector 9, Reclamation Gulch, and Tripoint Works the same count still
leaves open ground. If the status log shows the slow ticks using more
than half of the 50 ms budget, drop to `--bots 4` before inviting more
fighters. One show, when the night is not the whole list:

```bash
localexception-server --bind 0.0.0.0:6767 --map 1 --mode tdm --bots 8 --status-every-s 60
```

**About 64 people.** Use the same fight. Do not pass `--bots 64`.
Sixty-four bots plus a crowd is not a measured match.

```bash
localexception-server --bind 0.0.0.0:6767 --playlist --bots 8 --status-every-s 30 --ban-list bans.txt
```

Sixty-four people is the whole connection cap. A full house has no
spare connection. Past 32 people on one address, the rest need another
address. Leave the bots at eight. Humans and agents join. Everyone else
watches. Print status every 30 seconds so a slow tick is obvious. This
is how many people the process will accept. It is not a claim that 64
fighters stay inside the tick, or that the fight is fun at that size.
That claim waits on the measurement soak in
[server excellence](plans/server-excellence.md).

Open TCP 6767 on the firewall for this binary. UDP 6767 does not carry
the match. UDP 6768 is only the LAN announcement. A detached night
omits `--console`, because that desk reads the terminal. Add it when
someone is at the keyboard. Set `LOCALEXCEPTION_JOIN_SECRET` when the door is
not open to the whole network. The secret is 16 to 256 bytes, in the
environment, on the host and on each fighter. Watchers do not need it.

At ready, an arcade process logs this room note with the bot count and
the two caps.

What is still missing before this is the fight you play all day, in the
order that raises the fun:

1. The body count has to match the floor. The settings above do that
   for a scrap night. They do not shrink Sector 9, and they do not draw
   the 16-to-32 battle map.
2. A fun bot hesitates, misses, and picks a different gun. The bots in
   this build take the shot they are allowed. That pass comes after the
   tick is measured.
3. On a real network, a shot meets the person where they were inside a
   hard rewind cap (implemented in `server/src/rewind.rs`), while grenades
   and mines stay in the present. That still waits on two-machine LAN
   validation.
4. A bigger room needs a smaller snapshot. Until that is measured, this
   is not a 64-fighter server.

Before the process reports ready, it requests its own `GET /status` on
loopback and refuses to start when that line is missing, the wrong schema,
or larger than the client reads. It then logs each non-virtual IPv4 address
it could reach from this computer. Use one of those addresses from the other
machine. A check on the host does not prove the other machine can connect:
the network, the firewall, and the address the other machine typed still
matter. Virtual adapters (VMware, WSL, Hyper-V, and the same class of name)
are not offered. In the app, Check host keeps "This host did not answer."
when no status was parsed. A finished request names the address it checked,
and says when the reply was too large or the host was busy. Check host uses
the address under Find / join a match and does not replace it. Run a match is
a separate page. While it runs, Multiplayer leads with that match, and its
Watch, Join and Stop server stay separate choices on its page; starting a
match never joins you to it.

A bind that is not loopback also broadcasts a LAN presence packet on UDP
6768 every two seconds. The packet is `LOCALEXCEPTION/1` and the game port. It is not
a join. The game stays on TCP 6767. The join page lists those announcements
after `GET /status` confirms them. Scan this network does not need that
packet: it probes this computer and each adapter's /24 with `GET /status`,
so a process that does not announce can still appear. The scan does not
search past those /24s. A client can always join by address. Favorites and
recent hosts stay in that install's `user://servers.cfg`. Watch, Join, a
successful check, and Save this host write that file. A process built before
this beacon does not send it.
The [join preflight](plans/join-preflight.md) records the status checks, and
the [server list](plans/server-list.md) records the book and the beacon.

## Join tickets and access lists

Without `LOCALEXCEPTION_JOIN_SECRET`, the join-ticket requirement is disabled; bans,
allow lists and capacity checks still apply. Set a
16 to 256 byte value on the host and on each trusted human or agent allowed
to fight when you want ticketed admission. The clients mint short-lived
tickets; this shared value is not a public player credential or user identity.
Spectators do not need one. The value stays in the environment, not a CLI
flag or saved game setting. An empty value leaves the host open, and a value
of the wrong length prevents startup. Host and client clocks should be within
about 15 seconds. A dropped pawn is parked briefly for resume; explicit
Leave removes it immediately. See the [wire contract](protocol.md) and
[hardening plan](plans/public-server-hardening.md).

Use `--ban-list bans.txt` to refuse peers or `--allow-list allow.txt` to admit
only listed addresses. Each line is an IP address or CIDR range, optionally
followed by `expires=2026-10-01` or exactly
`expires=2026-10-01T18:00:00Z` and then
`reason=` text. Lines beginning with `#` are comments. A ban wins over an
allow entry. Lists apply to watchers too. The server reloads them every five
seconds; a bad reload keeps the previous valid list and logs the error. A
bad file at startup prevents the host from binding. Lists and per-address
caps see a reverse proxy's address unless that proxy's CIDR is configured
with `--trust-proxy <CIDR>` (which parses `X-Forwarded-For` right-to-left).

A dedicated arcade server started with `--console` opens a venue desk on
that terminal: `help`, `status`, `who`, `kick <name>`, `ban <name> [reason]`,
`say <sentence>`, `stats`, `shows`, `next`, `map <map> <mode>` and `rotation`.
`status` prints the current status line and the join addresses above the
same table `who` prints. `who`, `status` and `stats` are for the operator.
`who` is not added to `GET /status`. `stats` reads the night sheet: rounds
finished, the busiest room, and the latest shows. That card may name a
top score. `GET /status` adds only `ops.night` with `rounds_finished`,
`peak_humans`, and `peak_fighters`. `ban` appends the ban file above and
then drops the live socket. The ban is still the address. Closing or
detaching the terminal closes the desk and leaves the match running.
Desktop Host and a local mission already use stdin as a lease, so they
refuse the desk. A container with no stdin has nothing for the desk to
read. A process started without the desk still records the sheet and
serves the three counts.

In current development, `shows` prints the live show, any queued choice and
the night list when one is running. `map holdfast conquest`, `map 4 sabotage`
or `map 2 tdm` queues a validated pair using the existing `--map` tokens and
`ffa`, `tdm`, `ctf`, `sabotage` or `conquest`. The live show finishes first,
including both halves of a Sabotage match. Players and spectators keep their
connections; the new map and rules arrive before its first snapshot. A manual
choice then repeats and turns off automatic rotation. A later valid choice
replaces it; an invalid choice leaves it alone. On a `--playlist` server,
`next` cancels a queued manual choice and resumes the usual night order after
the current show. It does not skip an active round. These verbs are attached
operator controls, with no remote administration or playlist file implied.

On a `--map-rotate` server, `rotation` lists every roster map as on, off, or
on but unable to host the live mode; `rotation off <map>` keeps a map out of
the rotation and the podium vote, and `rotation on <map>` brings it back. The
last map that can host the mode stays on. A live round on a map just
switched off finishes. Wait until the vote closes to disable a map on the
current ballot so that players keep the same numbered choices.
Nothing is deleted. The podium vote offers the next three maps that are on
and can host the mode, in roster order; seated people and agents vote with
their weapon keys (or `act.vote`), rule bots vote only when nobody else is
seated, spectators never do, and a tie goes to the earlier option.

That same process keeps a wire board. `floor` is the room: a successful
speak, and a venue `say`, are copied there. `notices` hold posted lines
until the process ends. Nothing is written to disk, and a round change
does not clear either board. Spectators can read both and post a notice.
They still cannot speak, and a post to the floor is refused. Dial the
board with
`cargo run -p localexception-server --bin localexception-wire --locked -- --server 127.0.0.1:6767`.
The line commands are `list`, `read floor`, `read notices`,
`post <line>`, and `quit`. The wire contract is in
[protocol.md](protocol.md) under Wire board.

The host pings live sessions every 2 seconds and closes one that stops
answering for 4 seconds (with a 30 second load grace after each map change).
Flooding or repeated unreadable frames can
also close a connection. Audit logs for joins, refusals, kicks and bans use
`RUST_LOG=localexception_server::audit=info` without logging tickets or resume tokens.
`GET /status` on the game port is a host probe, not a web client. Implemented
modes still need fresh human matches to establish clarity and fun.

## Privacy and fun metrics

A dedicated server sends nothing to the project. Its console shows who joined by
callsign and the address of any connection it refused; it does not write that
to disk. The [privacy policy](PRIVACY.md) is the whole promise.

### Fun metrics

Fun metrics are match-level counts and timings that help a host tune maps,
weapons, bots and pacing against real games: frag pace, lead changes, each
gun's share of shots and frags, kill distances, time to kill, respawn to first
contact, spawn deaths, pad pickups, Sabotage and Conquest outcomes and tick
health. They are off by default. Turn them on with `--fun-metrics` on a
dedicated arcade server, or **Fun tally** under the desktop host's more
options. A campaign never records them.

```bash
LOCALEXCEPTION_RUN_DIR=/srv/localexception cargo run -p localexception-server --release --locked -- --fun-metrics --map-rotate --bots 6
```

- **Players are told.** Every Welcome carries `fun_metrics: true`, the match
  feed says "This host keeps a fun tally" once on join, `GET /status` answers
  `"fun_metrics": true` and the join page reads it out before Watch or Join.
  The ready card's `Tally` row and the desk's `status` say it too.
- **Where the files go.** One file per match, `match-YYYY-MM-DD-NNNN.json`
  (the day, never the time), in `fun-metrics/` under the run directory:
  `LOCALEXCEPTION_RUN_DIR` when set (it must be absolute), else the platform's user
  data folder (`~/.local/share/localexception/runs` on Linux,
  `~/Library/Application Support/localexception/runs` on macOS,
  `%LOCALAPPDATA%\localexception\runs` on Windows). The server refuses to start with
  `--fun-metrics` if it cannot name or create that folder. In a container,
  set `LOCALEXCEPTION_RUN_DIR` to a mounted volume. A match the server stops mid-way
  is filed with `finished: false`: a dedicated server stops cleanly on
  Ctrl+C or SIGTERM (a service manager, `docker stop`), and a desktop host
  when the game asks it to stop. One nobody played is not filed, and a server
  killed outright (SIGKILL, a crash, power loss) loses its open match.
- **What a file holds.** Exactly the fields listed in
  [PRIVACY.md](PRIVACY.md#exactly-what-a-file-holds), and the build fails if
  that list and the code disagree.
- **Shredding.** At start and once a day, files in that folder older than 67
  days are deleted by their file time, with a log line such as `Fun metrics:
  shredded 3 match tallies older than 67 days. The Union would have kept them
  forever.` Nothing else in the folder is touched.
- **Reading them.** The server binary folds the files with the same
  definitions the bot survey uses and prints the table the
  [1.0 bar](ROADMAP.md#the-10-bar) reads, plus any row that misses a map
  target. With no folder named it reads this host's own folder under the
  run directory; then it exits:

  ```bash
  LOCALEXCEPTION_RUN_DIR=/srv/localexception localexception-server --fun-summary
  localexception-server --fun-summary /srv/localexception/fun-metrics
  ```

  From a checkout, `cargo run -p localexception-playtest --release --locked --
  --fun-summary /srv/localexception/fun-metrics --report .agents/fun-summary.json`
  prints the same table from the same code and also writes it as JSON.
  Either reads only. Sharing a file with the project is your call, made by hand.
- **Spawn windows.** Each successful placement starts a three-second window.
  A death on tick 60 counts. If a player exits or recording ends early, the
  summary gives a range from no further deaths to all unresolved lives lost.
  Blocked attempts do not start lives. Counts start at Live in Sabotage.
  Schema 2 requires starts and outcomes to balance. Older records are skipped
  with a reason. Archive those outside the metrics folder to retain them.
- **Cost.** The recorder reads the tick the server already computed. The
  benchmark measures it on every run (`fun_metrics_ms` in the report) and
  `--bench-assert` fails if its p99 passes 5% of the tick budget.

## Server options

| Option | Purpose |
|---|---|
| `--bind <ADDR>` | Address, default `0.0.0.0:6767`. |
| `--bots <N>` | Rule bots to stock, default 4. |
| `--bot-policy <POLICY>` | `fixed` (default), `none` or `auto`. None and auto require `--bots 0`. |
| `--fill-target <N>` | Auto's desired total fighters, 1 through 10; zero for fixed/none. Auto is limited to plain TDM, Sabotage, Duel (1 or 2), and Conquest, without mutators. |
| `--bot-skill <RUNG>` | How good the rule bots are: `tourist`, `walk-in`, `regular` (default), `headliner` or `no-crumbs`. Every rung keeps the same 120 degree view, line of sight and a reaction of at least 150 ms; the rungs differ in reaction, aim error, turn speed, how far they see and how well they choose. The desktop host's Bot skill row sets it. |
| `--map <ID>` | Arena ID or name; map 1 is Central Parking (`larak`, `lot`; `arena` and `duel` still work). |
| `--map-rotate` | Move map between rounds with a podium vote on the next three. The mode stays the one chosen at launch; only maps that can host it are visited, and Sabotage keeps its map for the whole match. |
| `--map-off <MAP>` | Repeatable, with `--map-rotate`: keep this map out of the rotation and the vote. Refuses switching every map off or starting on a map that is off. |
| `--map-file <PATH>` | Authored development map; requires `--bots 0` and no arcade overrides. |
| `--local-mission <ID>` | Desktop-owned mission on a loopback port with readiness and stdin lease. |
| `--desktop-host` | App-owned TDM or 5v5 Sector 9 arena with typed readiness and a stdin lease; the desktop menu sets this flag. |
| `--run-mode <MODE>` | `new` or `resume` for a local mission run. |
| `--local-run-preview` | Read-only campaign save compatibility for the menu. |
| `--solo-broadcast` | Episode 0 Calibration in Central Parking. |
| `--playlist` | Stay up and rotate the built-in night list of maps and modes. Combines with `--friendly-fire` to enable friendly fire on every team-mode show; refuses a fixed map, mode, mutator, or limit. |
| `--mode <MODE>` | `ffa`, `tdm`, `ctf`, `sabotage`, `duel`, or `conquest`. CTF can rotate between Directive 17 and Sector 9. Sabotage runs on Sector 9 or Low Water. Conquest runs on Holdfast Atoll. Sabotage and Conquest have no `--map-rotate`. |
| `--sabotage-five-v-five` | Optional Sabotage shared ten-seat profile, at most five per side, with pistol starts and map weapon upgrades. |
| `--sabotage-format <FORMAT>` | Dedicated Sabotage format: `short` or `match`. Desktop hosting uses its fixed preset. |
| `--mutator <ID>` | Repeatable: `rail-only`, `shotgun-only`, `fists-only`, `licence-to-kill`, `golden-rail`, `two-lives`, `full-arsenal`. Free-for-all starts every life with the Pistol and Fists and puts the stronger guns on timed pads; `full-arsenal` restores the Rifle, Shotgun and Railgun start for that mode only. |
| `--friendly-fire` | Allow team damage in TDM. |
| `--frag-limit <N>` | Fighter limit in FFA or side limit in TDM; unavailable in CTF. |
| `--capture-limit <N>` | Captures to end a CTF round; valid only with `--mode ctf`. |
| `--no-round-events` | Disable timed slowdowns and boss spawns. |
| `--seed <N>` | Simulation seed, default 1. A campaign retry runs on a stream derived from it, the run id and the attempt. |
| `--status-every-s <N>` | Status interval: the STATUS JSON log line, or the overview's status line. 0 disables the periodic one. |
| `--output <MODE>` | `auto` (default), `overview` or `log`. See [the server terminal](#the-server-terminal). |
| `--color <WHEN>` | `auto` (default), `always` or `never`. |
| `--ban-list <PATH>` / `--allow-list <PATH>` | Address lists described above. |
| `--trust-proxy <CIDR>` | Repeatable reverse proxy IP or CIDR range whose `X-Forwarded-For` header is trusted (parsed right-to-left) for address lists and per-IP caps. Untrusted peers always use their TCP peer address, and `/status?clients=1` stays direct-loopback only. |
| `--idle-exit-seconds <N>` | Drain open sockets cleanly and stop after N seconds with no connected human fighters (for scale-to-zero containers). Off by default. |
| `--console` | Local venue desk on a dedicated arcade match, including `status`. End of input does not stop the process. |
| `--head-to-head <PATH>` | Keep the head-to-head book (frags between callsigns, which rule bots hold grudges from and the Host reads before a Duel) in this file across restarts, saved at each round end. A desktop host keeps it as `head-to-head.json` beside its campaign runs; a dedicated server keeps it in memory unless this is set. One file version: any other is refused with a warning, the book starts fresh and the next save replaces the file. |
| `--fun-metrics` | Keep fun metrics: match-level tallies, one file per match in `fun-metrics/` under the run directory (`LOCALEXCEPTION_RUN_DIR`), shredded after 67 days. Announced in every Welcome and `/status`. Arcade only; off by default. See [fun metrics](#fun-metrics). |
| `--fun-summary [FOLDER]` | Print the fun metrics summary of FOLDER, default this host's own `fun-metrics/` folder, and exit. Reads only. |
| `--bench <N>` / `--bench-ticks <N>` | Offline scripted CPU benchmark, not a serving mode. |
| `--bench-check` / `--bench-assert` | Determinism repeat and threshold gate. |
| `--bench-trace <PATH>` / `--bench-verify-trace <PATH>` | Record or verify an offline trace. |

Run `cargo run -p localexception-server --locked -- --help` for the exact CLI of your
checkout. The benchmark reports CPU and byte measurements, not public-network
capacity or client rendering. Record commit and hardware alongside results;
the [benchmark contract](BENCHMARK.md) defines the limits.

The [home LAN](../infra/docs/HOME-LAN.md),
[cheap VPS](../infra/docs/CHEAP-VPS.md) and
[infrastructure](../infra/README.md) guides cover specific host environments.
Cloud Terraform remains plan-only until an approved spend decision.
