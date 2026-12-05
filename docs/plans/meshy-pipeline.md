# Bounded 3D asset production

**Status:** shipped, 2026-10-03, [PR #339](https://github.com/blisspixel/fragr/pull/339).
The full [implementation CI](https://github.com/blisspixel/fragr/actions/runs/37156405220)
passes. Native tooling and the first model pilot are proven. Runtime art acceptance
remains in flight under art excellence; the
[initial Clerk presentation](clerk-model-presentation.md) records the technical
integration. The [Union uniform revision](union-field-uniform.md) replaces its
photographic direction with a deliberately stylized black/red source.

## Goal and scope

Nick selected Premium for Local Exception, configured `meshy` in the ignored `.env` and
requested live API credit checks in the developer tool. The October 3 pilot balance probe
returned HTTP 200 and 3,100 credits. Build a reusable native account checker and
bounded image-to-3D and humanoid-rigging path within `tools/spritegen`.
The first pilot targets one enemy, one weapon and one prop within 150 existing
credits. References and returned models remain candidates until inspected in
Godot; a generated mesh is not a finished asset or final campaign acceptance.

The [completed pilot evidence](../evidence/meshy-pilot-20261003.md) records four
model candidates, a character rig with walk/run clips and seven rendered GLBs.
It consumed 125 net credits with 15 additional credits held conservatively after
a refused request. The pilot's final account check reported 2,975 credits. The Clerk subsequently
supplies the selected directional sprites through PR #340; the weapon and prop
remain candidates. The topology generator comparison was not submitted.

The subsequent stylized Clerk model and rig consumed 40 credits under a separate
bounded plan. Its final free check reported 2,905 available credits and the
unchanged 15-credit local hold. Net locally tracked consumption is 165; a separate
30-credit account decrease has no local production receipt. The new source,
directional poses, lighting and guard-room replay are
[recorded separately](../evidence/union-stylized-20261003.md).

No new cash purchases, top-ups, runtime API calls or paid CI calls. Server
simulation, collision and campaign facts remain unchanged. Animation authoring,
full roster conversion and twelve complete environment kits remain separate art
acceptance work under the existing roadmap's art rung.

## Architecture and contracts

- Reuse the existing HTTP transport, dotenv integration, durable locked ledger,
  dollar cap and synced artifact writes. Bind each credential to its own API origin.
- Add `meshy-check` for a free live balance and optional requested-credit preflight.
- Add `meshy-gen` for strictly described model or rig stages. Both a credit ceiling
  and dollar ceiling are required. Reserve before POST; never automatically retry
  an uncertain submission. Resume known tasks through GET and download only.
- Check the account balance for the whole fresh batch, then immediately before
  each paid stage. Deduct unresolved local reservations conservatively. API or
  schema failures refuse generation. External account activity can race a check;
  provider refusal must remain observable and never trigger top-ups.
- Use one output/ledger directory for the account's pilot, unique stage IDs and
  exact request identities. Existing request receipts and uncertain reservations
  survive restarts. A missing output cannot authorize a new paid request.
- Validate origin, task IDs, bounded responses, task ownership, output URLs and GLB
  framing. Import and inspect the model separately before runtime selection.
- Accept `meshy` and `MESHY_API_KEY` in the existing ignored dotenv file. Never
  print credentials or provider error bodies. No new dependency or scripting runtime.

## Current API and prices

Meshy released API v2 on December 2, 2026. Feature development on v1 ends January 15, 2027, and v1 endpoints with v2 equivalents close March 15, 2027. The account uses its existing Bearer key. [Migration guide](https://docs.meshy.ai/en/api/migrate-to-v2) · [Authentication](https://docs.meshy.ai/en/api/authentication)

| Operation | Path under `https://api.meshy.ai/openapi/v2` | Receipt or output |
|---|---|---|
| Free account check | `GET /balance` | Total balance, monthly credits and their reset time, and permanent credits |
| Create a model | `POST /image-to-3d` | Task object with a top-level `id`. The completed GLB is at `output.model_urls.glb`. |
| Create a humanoid rig | `POST /rigging` | Task object with an `id`. The rigged GLB and basic walk/run clips are under `output`. |
| Read either task | `GET /tasks/{id}` | Task type, status, charge and output. This route can also read v1 task IDs. |

[Balance](https://docs.meshy.ai/en/api/v2/balance) · [Image to 3D](https://docs.meshy.ai/en/api/v2/image-to-3d) · [Rigging](https://docs.meshy.ai/en/api/v2/rigging) · [Tasks](https://docs.meshy.ai/en/api/v2/tasks)

The tool pins the geometry model through `ai_model` and sends `texture_model: "meshy-7"` for PBR textures. V2 rejects the old `model_type` parameter. Checked December 5, 2026, these are the credit costs for the options the tool accepts. Its dollar ceiling values each plan credit at $0.02. [Migration reference](https://docs.meshy.ai/en/api/migrate-to-v2/reference) · [API pricing](https://docs.meshy.ai/en/api/pricing)

| Stage | Credits | Reservation value |
|---|---:|---:|
| Meshy 7.1, standard geometry, 2K or 4K textures | 30 | $0.60 |
| Meshy 7.1, Ultra geometry, 2K or 4K textures | 35 | $0.70 |
| Smart Topology T2, standard geometry, 2K or 4K textures | 15 | $0.30 |
| Biped rig with the character's height in metres and the `meshyrig` skeleton | 5 | $0.10 |

Keep the biped source and each accepted animation locally. V2 rigs use metres and can include unweighted tip bones. Inspect orientation, height, bind pose and walk/run clips in Godot before replacing an existing rig. API download URLs expire. Preserve the source rights, required notices and hashes with each accepted asset. [Rigging outputs](https://docs.meshy.ai/en/api/v2/rigging) · [Asset retention](https://docs.meshy.ai/en/api/asset-retention) · [Terms](https://www.meshy.ai/terms-of-use)

## Commands

Set `meshy=<key>` or `MESHY_API_KEY=<key>` in the ignored root dotenv file. Conflicting aliases are refused. From the repository root, check and bound the single 35-credit model example below.

```sh
cargo run -p localexception-spritegen --locked -- meshy-check --out art/raw/meshy-pilot-20261003 --required-credits 35 --report .agents/meshy-balance.json
cargo run -p localexception-spritegen --locked -- meshy-gen --spec .agents/meshy-models.json --max-credits 35 --max-spend-usd 0.70
```

`meshy-gen --max-credits` accepts 1 to 1,900 since 2026-10-23 (`MAX_CREDITS`,
Nick's reported monthly allowance), replacing the earlier 1 to 250 range after
the 2026-10-18 funded-balance ceiling decision. `--max-spend-usd` is still
required and capped by the shared `HARD_CAP_USD` ($40), so a whole allowance at
$0.02 per credit fits one explicit cap. The cap is an outer bound: the live
whole-batch balance check, retained holds, the per-stage 250-credit reservation
valuation and the 32-stage spec limit are unchanged, and each run's ceiling is
set from its own preflight inside the live usable balance.

Receipts use `create_new`, so an existing report is not replaced. Generation uses
the existing locked `ledger.jsonl`. A conservative pending hold may count credits
already deducted by the provider; reconcile before raising a budget. Separate
ledger directories do not provide an account-wide cap, so retain one account's
production directory and serialize work. Other account users can race a live check.

### Resume a reserved stage

Use the original spec, stage ID and output directory. When the ledger already contains a task ID, rerun the same `meshy-gen` command. The tool extracts the ID from a matching legacy receipt and polls the v2 task route. It uses the provider's `Retry-After` delay when present, with a five-second fallback. A poll cycle allows up to 240 task reads and 20 minutes of requested delays. A timeout or a succeeded task whose charge is still unknown retains the hold for another read. [Task reads](https://docs.meshy.ai/en/api/v2/tasks) · [Rate limits](https://docs.meshy.ai/en/api/rate-limits)

If the POST response was lost, verify the existing task ID for that exact reservation in the Meshy account first. Attach it locally, then rerun the original command. If no task ID can be verified, retain the reservation.

```sh
cargo run -p localexception-spritegen --locked -- recover --out art/raw/meshy-pilot-20261003 --frame-id "$stage_id" --request-id "$task_id"
```

### Model specifications

Model specifications reject unknown parameters and case-colliding IDs. Example:

```json
{
  "out_dir": "art/raw/meshy-pilot-20261003",
  "jobs": [{
    "id": "clerk-model",
    "kind": "image",
    "image_url": "https://example.com/owned-character-reference.png",
    "geometry_resolution": "2k",
    "texture_resolution": "4k",
    "target_polycount": 12000,
    "pose_mode": "a-pose"
  }]
}
```

That exact model stage is 35 credits under the checked price table. The tool pins
7.1, textured PBR triangle output, remeshing and GLB only. Image enhancement is
disabled to preserve the supplied design. The 12,000-face target is an initial
character candidate budget, not measured performance. `standard` geometry costs
30 credits. Use `pose_mode: ""` for props and weapons. Rigging is a separate
5-credit stage with `kind: "rig"`, `input_task_id` and `height_meters`; submit it
only after inspecting the character model. Record provider-reported consumption
separately from reserved dollar equivalents. No auto-rigging promise covers a
mechanical crawler, floating Notary or a malformed humanoid.

For a controlled hard-surface comparison, `ai_model: "meshy-t2"` selects Smart
Topology, with `geometry_resolution: "standard"` and at most 15,000 faces. A
textured 2K/4K stage costs 15 credits; Ultra geometry and remesh parameters are
excluded. Current documentation describes cleaner topology and separated parts,
but inspect actual output nodes before promising a moving pump or mechanical
assembly. The pilot may compare a second Shotgun and generator using this path,
remaining within the same 150-credit allowance (140 including the character rig).

Preserve raw GLBs privately. Before public acceptance, inspect normals, embedded
PBR maps, silhouette from all sides, actual triangle count, unit scale, foot origin,
skin weights and motion. Keep authored CRT emission separate because 7.1 does not
return emission maps. Weapons need separate moving parts and appropriate hand
registration; a static fused mesh cannot replace a working first-person weapon.
Inspect raw metadata for public attribution rules, preserving required copyright
and license notices. The models do not create collision or server authority.

## Verification and acceptance

Offline transports must prove live-balance failure, malformed/insufficient credit,
whole-run and per-stage caps, pending holds, reservation-before-POST, uncertain
submission refusal, unchanged request identity, resume without another POST,
bounded polling, invalid output and artifact recovery. Test dotenv aliases and
CLI refusal before loading a key. Paid or external services never run in tests.

Run format, warning-denied clippy, workspace tests and the unfiltered coverage
gate. Run the native free checker with the actual key and a sanitized receipt.
For the pilot, record priced stages, actual balance snapshots, IDs and output
hashes, then require clean Godot imports, inspected renders and a quality verdict.
Full-client and gameplay gates remain required for any runtime integration.

## Handoff

The existing art increment shipped as v0.68.0. Its Low Water playthrough records
the prior integrated assets, not future Meshy candidates. The 3D pilot does not
promise the whole campaign's art will be finished in one or two subscription months.
Measure accepted-output yield and production time before revising that estimate.
