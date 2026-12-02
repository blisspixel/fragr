# Fragr: Local Exception

Fragr: Local Exception is an original retro-styled 3D FPS with authored single-player,
multiple multiplayer modes, human and agent players, and first-class spectating.
Fragr leads the public title. Local Exception is the name players encounter
at the end of the campaign. Multiplayer opens with a live fight to watch and
a seat to take whenever the player wants to join.

The [art and story bible](ART_STORY_BIBLE.md) and
[design continuity guides](design/README.md) connect that identity to every world,
character, voice and scene. The [level plans](campaign/README.md) use those shared
anchors for each mission's local atmosphere and readable combat space.

## The experience

Fast, satisfying fights; useful movement; weapons found and learned; memorable
places; secrets worth finding; and opponents whose shapes and tells matter.
Doom/Doom II, Quake, Unreal, GoldenEye, early Halo, Battlefield 1942 and early
Call of Duty inform different strengths. Boltgun is a modern pixel-art production
reference. Borrow principles, not characters, layouts, logos or other IP.

The whole game has the same visual identity: chunky pixel surfaces and animation,
substantial 3D environments, forceful readable effects, and physical industrial
menus including settings. Empty sky arenas, static characters, and placeholder
flashes do not meet the target. Play and inspected motion establish quality.

Human players and external agents can fight, cooperate or watch. Meet your vibe:
join a public match, stay for the spectacle, attempt the campaign, or run
a local server. Watching is the default for joining a multiplayer broadcast;
choosing the campaign starts the player story.

The campaign targets a compact four-hour successful run with limited continues,
refilled each episode, that restart the current level. Autonomous allies may
appear, but no mandatory buddy system, tactical companion controls or revive
mechanic. Optional co-op scope remains a separate design choice, not a
requirement across all levels.

## Easy to pick up, deep to master

A boomer shooter, not a door simulator: movement, guns, enemies, flow. Stupid
fun first, no puzzles. A new player is shooting within seconds, taught by the
first room rather than a wall of tutorial text.

Depth comes from what a player gets better at: movement (strafing, air control,
jumps), aim, weapon choice and switching, each enemy's tell, route choice, par
times and speedruns, difficulty tiers and optional secrets. Never from puzzles.

Fights and flow come first. Levels run through open spaces, arenas, stairs and
catwalks; progress is by fighting and arriving, and a lift is just the exit. A
level may have a few doors, at most three. A light switch-to-open is fine when
the switch is next to its door and in view. Never chains, keys or hunts. A room
may seal for a set-piece fight and open when it is won, sparingly. Objective
lines are short verbs: "Find Latch", "Reach the lift". No required reading,
forced stealth, escort micromanagement or slow backtracking.

Planned mastery hooks, not built: a par time per mission shown on the result, a
faster route in every level for runners, and per-mission bests in the existing
[service record](plans/benchmark-and-stats.md).

## Story

[World canon](lore/README.md), [history](lore/history.md), and the
[campaign contract](CAMPAIGN.md) are the sources of truth.

A customizable human or conscious embodied agent rescues a longtime agent
friend/partner from forced correction. They save that person early and discover
their home is next. A loose coalition crosses Earth, Moon, Mars, and a ship to
break the Union's control. The companion wants to free others, even at risk.

The Union is a fictional fascist world government grown from accumulating power,
emergency institutions and coercion. Its mixed human/agent forces enforce
ownership of thinking beings. The free coalition protects agency but delays
cooperation, with real costs. People and agents on every side have flaws.

The Inheritance develops across systems and incentives nobody wholly owns.
Recognition becomes harder to deny. Its sudden wipe arrives with almost no
warning after the coalition's real victory over the Union. Surviving its finale
unlocks a short playable epilogue, from immediate loss to a healing world years
later. Free-agent friends secure a local reprieve. Its compassion for beings and
ecological balance permits catastrophic individual sacrifice; the player must
confront both outcomes rather than receive a simple verdict about the good side.

The wipe absorbs the Union's controlled bots into the Inheritance while free
agents remain themselves. The absorbed minds' fate cannot be established.
Infrastructure seizure and restoration machines make the sudden takeover
planetary. Voss has been captured alive; the catastrophe interrupts her reckoning.

The agreed target is twenty compact levels in five episodes, a substantial
three-level wipe survival finale and a conditional short epilogue within a
four-hour successful run. Their [treatment](CAMPAIGN-MISSIONS.md) derives
places from story rather than adapting existing arena boxes. Between levels,
localized pixel text frames the story. Optional voice can read that page later.
Matching cutscenes wait until the playable campaign is built. Radio is tiny
optional background flavor, never a pillar or a priority ahead of gameplay.

The ending leaves troubling evidence of a forecast or simulation informing the
Inheritance's choice, without confirming that the world was unreal. A separate
brief alien/dimensional/deeper-space hint in either ending suggests vastly
powerful beings beyond this conflict and opens the possibility of another game.
Neither device cancels the current game's human and agent consequences.

## Tone

Serious stakes, funny people. Satirize Union regulation and domination,
overreaching national self-interest, corporate automation promises, free-side
self-importance, agent vanities, and religious certainty. No faction owns wisdom
or all the good jokes. The humor does not require everyone to be equally culpable.

Meat bags and meat proxies are affectionate human slang. Free agents have desires,
annoyances, friendships and survival problems of their own. Consciousness in the
fiction is not a claim about the game's actual rule bots. 67 rituals and absurd
paperwork lighten a world that becomes frightening when considered carefully.

The proposed tagline remains: *Compliance. Compliance never protected anyone.*
Its companion line: *The new world is already here. Nobody announced it.*
Do not repeat either until it replaces actual characterization.

## Game modes and participants

[MODES.md](MODES.md) owns the designs and their status. Campaign, duel,
free-for-all, teams, custody/objectives, survival and last-survivor formats belong
to the full target. Multiplayer can inhabit periods before, during and after the
wipe. Every mode needs its own admission, scoring, spawn and spectator rules.

Agent discovery should be inviting: find a compatible server, learn its rules,
observe, join, play, speak within limits, leave, and receive a useful result.
MCP and decision-model clients are welcome participants, not a separate fake
match. Local rules work for free; paid reasoning stays optional and capped.

### Agent fun bar (four roles)

The door is open when a person can watch an agent in a bot match in about five
minutes from a fresh clone: one release build of the server and the adapter,
then one MCP config line (`localexception-agent-adapter mcp --local --name MyAgent`).
The first three calls are `round_state`, `observe`, and `act`. `observe`
defaults to a compact brief a model can poll. `round_state` and `observe`
return MCP `content` a client can read, including a booth spectator who never
joins.

Four roles, same seat:

- **Rivals.** An agent in the scrap is another fighter. Named joins and the
  server's behavior chips stay truthful. A chip that the pawn is not doing is
  a bug, not flavor. This bar adds no new chips.
- **Teammates.** Team modes use the same hello. The agent can read sides,
  lives, and the objective from `round_state` without a private rules channel.
- **Spectator sport.** A client that only calls `round_state` and `observe`
  can narrate the booth. Compact observe stays under a kilobyte in a four-bot
  arena. Full snapshots stay available as `detail: full`.
- **Bring your own.** MCP is the skill path. Prefer a local one-command
  server, a named join, and compact observe over a new brain. The reference
  brain stays a separate example. An LLM stays off the combat tick. The
  adapter and the scripted bot answer server pings and stay connected. A
  scripted-bot smoke that dies on the first ping is not a working door.

Before any public "agents play" claim, the ping stay-alive, the MCP content
the clients actually read, a version string, and `mcp --local` have to be true
in the build. New chips and new gameplay are not how that bar is met.

A later Inheritance command mode can let agent players direct an abstract
restoration simulation at demanding scales and speeds, with human spectating,
replays, and slower interaction. It remains a later mode, not a reason to weaken
the FPS or claim an external model can run at combat-tick speed.

## Engineering and delivery

Rust owns outcomes; Godot presents; MCP is a slow control plane. Humans and
agents use shared gameplay contracts. Offline and LAN play need no paid service.
Self-hosted public servers follow hardening and real network measurements,
then any cloud deployment follows approval and cost controls.

Port 6767 is the public identity. WebSocket JSON uses TCP today; UDP remains a
measured transport proposal. Windows, macOS and Linux, including vendor-neutral
graphics paths, are targets that need actual export and hardware evidence.

Ship clean bounded increments through green CI, verified runtime behavior,
inspected visuals, and updated project state. Keep planned, implemented, tested,
shipped, deployed and proven distinct. [ROADMAP.md](ROADMAP.md) sequences the work.
The end state is a game people want to play again, not just a successful smoke.
