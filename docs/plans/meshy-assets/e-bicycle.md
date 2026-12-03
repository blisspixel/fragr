# Civilian bicycle

Two repaired bicycles stand in the years-later court in Still Here. Their rust enamel frames, dark tyres, green chain guards and rear racks are visible from the walkway. The headlamp faces along positive X at both placements. At first light the court is empty of bicycles. The models are static scenery. [Still Here](../../campaign/epilogue-still-here.md)

## Source and finish

The original Low Water bicycle painting was the image input to Meshy 7.1 job `refuge-bicycle-20261202`. The standard geometry and 2K texture job consumed 30 included credits. The retained source has 3,887 triangles. Fitted to 1.72 metres long, the selected bicycle stands 0.89 metres high and spans 0.61 metres across the bars. [Source painting](../../../client/art/production-20261003/prop_bicycle.png) · [Source and selected file hashes](../../../client/assets/models/campaign/refuge_bicycle.glb.json)

In the lit court, the initially prepared paint broke up both tyre rings against the worn paving. The local finish assigns continuous dark rubber, leather grips and saddle, Low Water rust and green enamel, and ochre repair bands to the fitted triangles. The front and rear stay distinct from eye height. Both bicycles share one mesh and one material. [Offline finish recipe](../../../tools/prepare_refuge_bicycle.gd)

## Rebuild locally

With the retained `art/raw/meshy-pilot-20261003/refuge-bicycle-20261202-0.glb` in place, run the pinned Godot engine from the repository root.

```bash
"$GODOT_BIN" --headless --path client --script ../tools/prepare_refuge_bicycle.gd -- "$PWD/.agents/bicycle-build"
```

The output directory contains `refuge_bicycle.glb` and its provenance manifest. The `fit` subdirectory holds the intermediate model and geometry report. The shared preparation pass verifies the source fingerprint and scales the bicycle before the local finish runs. [Asset plan](../meshy-full-game-assets.md)
