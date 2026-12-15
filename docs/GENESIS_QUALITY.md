# Genesis terrain quality

Genesis uses its own seeded worlds as the reference. Run the fast sample during development and the full panel before merging generator changes. Both run in CI.

```sh
cargo test -p civcraft-mapgen --lib genesis_quality_sample -- --nocapture
cargo test -p civcraft-mapgen --lib genesis_quality_sweep -- --ignored --nocapture
```

The sample generates 45 worlds. The full panel uses 24 seeds across five sizes and three landforms for 360 worlds. Half use default settings except for landform. The remaining cases vary climate and temperature, pairing 60% water with younger worlds and 80% with older worlds. These are stress cases, not an exhaustive factorial study.

## What changes the landscape

Geology, erosion and climate supply the physical fields. Rivers are routed before soil classification. Maps with room for at least five regional cells in each direction use a broad, longitude-periodic variation in soil retention. The effect tapers near desert margins. Tiny and Small retain the local moisture model.

Upland refinement opens passes and thins interiors before the biome boundaries are shaped. After that, slope refinement connects ridges and blends foothills. Lowland edits keep the overlay and its underlying soil consistent. Place resources and starts only after terrain is settled.

## Reading the sweep

Each seed must pass terrain, drainage, resource spacing, land budget and start checks. The panel also requires all eight strategic types and at least one productive expansion option per start. This is a test of the selected worlds, not a guarantee for arbitrary custom dimensions.

The following limits apply per map size. Map-level percentages are averaged equally. The cramped-start percentage counts individual capitals.

| Measure | Acceptance band |
| --- | --- |
| Hills and mountains as a share of land | 8–22% |
| River tiles as a share of land | 9–26% |
| Regional contrast | 10–36 points on Tiny, 14–36 on Small, 18–36 elsewhere |
| East–west contrast | At least 55% of the corresponding lower bound |
| Uniform samples | At most 18% |
| Starts with fewer than three productive expansion options | At most 5% |

Sample 5-column by 9-row windows every three columns and four rows, wrapping longitude. Keep windows with at least 23 land tiles. Contrast is the population standard deviation of the percentage of land with plains or desert soil. East–west contrast averages that statistic within latitude bands with multiple samples. This catches maps that vary only from pole to equator. A uniform sample has over 90% plains or desert soil, or over 70% forest or jungle.

These bands catch large regressions. For smaller changes, compare paired seeds, inspect extreme regions in both terrain sets and repeat on fresh seeds. A higher contrast score can also mean excessive biome blocks. Review it alongside uniformity and starting conditions.
