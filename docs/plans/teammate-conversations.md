# Conversations in the world

[Issue #648](https://github.com/blisspixel/fragr/issues/648) covers an optional experiment. The [roadmap](../ROADMAP.md#full-build-order) sets its order.

## A conversation worth staying for

Try this after the rescue, somewhere safe where both friends are already present. Keep walking, look around or leave. The player can hold a key to speak, type, interrupt mid-sentence or ignore the offer. Never pause the level. A quiet companion should also be good company.

> **Player**  You know that pump's gonna break again.
>
> **Latch**  Good. I left my wrench in it.
>
> **Player**  You worried about going back?
>
> **Latch**  Yeah. You were going to say we could skip it, weren't you?
>
> **Player**  I was going to offer to carry the tools.

Later, if they discussed carrying the tools and find themselves facing another repair, Latch might ask "Still volunteering?" If the player said nothing, leave the joke alone. Treat the wrench as teasing. It never appears in inventory. Let the conversation wander away from the mission. This is a writing test, outside the authored script.

## Who is speaking

Give each speaker a versioned brief rooted in [cast](../lore/cast.md) and [voice](../lore/voice.md), a current concern, a relationship, a reason to disagree and subjects they cannot know. At every turn supply just the current place, who is nearby, what that speaker witnessed, the relevant past exchange and the immediate topic. Use confirmed events visible to that character. Drop stale replies after a scene change. Keep future scripts out of the model input.

| Speaker | What matters | What changes with familiarity | Boundary |
|---|---|---|---|
| Latch | A longtime friend with their own plans. Wants other captives free and wants to live. | Dry callbacks, unfinished jokes, a more candid admission of fear. Can challenge a choice. | No obedience routine. No contact in custody. Never pre-empt the bench ending. |
| Mara Venn | An organizer counting time and people waiting. | Remembers a specific offer, asks what it would cost, volunteers a concern of her own. | Cannot pledge a community's help or repeat a private exchange she missed. |
| League rival | Saw a play in this match. | Teases a repeat mistake, gives credit for the comeback. | Identified as a bot. No campaign knowledge, private speech, unseen positions or personal attacks. |

## Memory belongs to the run

Keep recent turns in memory. Save only bounded, inspectable summaries per profile, run and character with a checkpoint, topic and origin. Distinguish things the player said from shared events. A disputed recollection can be corrected or forgotten. Let the player opt out and clear memories across checkpoints. Never retain microphone audio or a transcript archive. Rebuild context after a retry from the surviving branch. Test two runs, two characters and a deletion followed by restore. Generated dialogue cannot issue commands, change rapport through a claimed event, grant items or advance missions.

## Audition local models

Recheck the latest upstream releases at trial time. Benchmark [Moshi](https://github.com/kyutai-labs/moshi) for overlapping speech and [PersonaPlex](https://github.com/NVIDIA/personaplex) for role consistency against a modular path using [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) recognition and synthesis around a local dialogue model. PersonaPlex weights have separate NVIDIA terms. Treat it as a comparison candidate. Prefer open-source components. Check redistribution rights separately for every weight, voice and runtime. Never imitate a performer from recorded game lines.

Run locally in a cancellable worker outside the simulation. Compare cold start, disk, peak RAM and VRAM, frame times, median and p95 time to first audible reply, interruption delay and stale turns on the three desktop targets. Test CPU first, then accelerated paths with the game running. Use the same scripted mic inputs, noisy room, silence, long detour, false claim and return visit. Score wrong-speaker memories, spoilers, invented facts, repetitions and missed callbacks separately. Test captions, typed corrections, missing mic and missing models. No runtime payment, required downloads or remote calls.

## Multiplayer

Show the adults recommendation before joining. Default live voice off. Offer push-to-talk, clear transmit and speaker indicators, team and lobby separation, instant mute/block, mute all, reporting and host moderation before public use. Keep incoming speech out of character inference and persistent memory. Test channel changes, spectating, reconnect, loss and slow receivers with a bounded audio queue separate from gameplay. Compare simulation timing against voice disabled. An advisory alone cannot solve abuse.
