# Recall Notice campaign prologue

First in-engine rough cut for [#641](https://github.com/blisspixel/fragr/issues/641), using the existing CampaignOpening and ScenePlayer, not a new mission. These are original provisional stills and draft translated captions, not finished art or historical images. No new narration is bundled; the four original beats retain their optional files. Playback is reader-paced, so the 90–120 second timings below are editorial targets only. Final voice, timed edit, native-scale art review, and first-player comprehension remain open.

## The eight beats

| Scene | Editorial time | Image and story |
| --- | ---: | --- |
| Preserve | 0–14 s | A reading light and an open book; humans teach, help, and keep knowledge. |
| Burning | 14–30 s | Physical pages burn in public. Some join, some look on, someone keeps a copy. |
| Relief | 30–44 s | Humans and embodied agents make ordinary services work together. |
| Home | 44–54 s | The existing pump repair and Latch's joke about their contract. |
| Address | 54–64 s | Voss turns protection into a demand for obedience. |
| Districts | 64–77 s | Intake views from several districts and an unnamed agent refusing to lose who they are. |
| Recall | 77–89 s | The existing Latch seizure at home; the worldwide policy becomes personal. |
| Pursuit | 89–100 s | Mara names Annex 67, the service entrance and the transfer record. |

The public book fire is an original visual illustration, not a recreation attributed to a specific victim or archival frame. [USHMM's history of the 1933 book burnings](https://encyclopedia.ushmm.org/content/en/article/book-burning) gives context for participation, power, and persecution; it is no license to copy images. The analogy is about erasure and control. Model restrictions, forced work, and a forced rewrite are distinct acts. Keep agency and complicity on screen, not a lecture equating every restraint with slavery or treating the fictional Union as a present-day organization.

## Campaign continuity check

- M01 still starts at Annex 67, and Mara's existing direction and the in-game recap survive a skip. M02 still rescues Latch and is where the group learns who is next.
- M12 can show decent people delaying aid; M13's work quotas continue the coercion thread. M17 captures Voss alive rather than turning the story into revenge.
- M18–20 and Still Here can make the historical visual rhyme legible after the fact. The Union's control machinery outlives the people commanding it and is taken over during the Inheritance's wipe. Do not forecast that twist in the intro. The artwork can echo erasure, while the epilogue leaves room for disagreement about what happened and what it meant.

## Verification

- `godot --headless --editor --path client --import`
- `godot --headless --path client --script res://scripts/test_story_scene.gd`
- `godot --headless --path client --script res://scripts/test_campaign_opening.gd`
- Use the existing local campaign harness and then a real pad at 720p and 1080p: finish, skip at the start, and skip over Districts. Check that control handoff is clean, existing objective appears, mission retry does not replay the movie, and no transfer/rescue logic has changed. Check sound-off and each supported locale. Ask an unbriefed viewer what the Union offered, what agents stand to lose, whether it is happening beyond Latch, and why going to Annex 67 cannot wait.

When replacing the rough paintings or adding voice, keep exact provenance, size and readback checks. Add one approved clip per caption beat through the manifest's existing Voice path; verify alignment, localization, and stop-on-skip. No effort in this rough cut requires a new provider or dependency.
