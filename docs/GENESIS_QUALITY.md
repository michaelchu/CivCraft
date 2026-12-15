# Genesis terrain quality

Genesis uses its own seeded worlds as the reference. Run the fast sample during development and the full panel before merging generator changes. Both run in CI.

```sh
cargo test -p civcraft-mapgen --lib genesis_quality_sample -- --nocapture
cargo test -p civcraft-mapgen --lib genesis_quality_sweep -- --ignored --nocapture
```

The sample generates 45 worlds. The full panel uses 33 seeds for each of the 15 combinations of map size and landform, totaling 495 worlds. The first 12 seeds use default settings except for landform. The next 12 preserve the original stress cases. The last nine cross all three water levels with all three world ages while varying temperature and climate.

## Generation order

[Genesis](../crates/civcraft-mapgen/src/mapgen/genesis/mod.rs) coordinates physical fields, shorelines, hydrology, biomes, relief, resources and starting positions. River incision changes the slopes used for land classification. Final soil smoothing follows the last relief edits. Grid traversal order breaks ties, so preserve it when reorganizing a pass.

[Start allocation](../crates/civcraft-mapgen/src/mapgen/genesis/starts/allocation.rs) consumes campaign randomness only when island quotas succeed. [Start refinement](../crates/civcraft-mapgen/src/mapgen/genesis/starts/mod.rs) runs after bonus grassland placement and uses the same opening yields. Strategic resources are excluded from both evaluations. Bonus grassland inherits grassland eligibility. Resource balancing runs last and protects the final capital radii.

## What changes the landscape

Geology, erosion and climate supply the physical fields. Rivers are routed before soil classification. Maps with room for at least five regional cells in each direction use a broad, longitude-periodic variation in soil retention. The effect tapers near desert margins. Tiny and Small retain the local moisture model. On custom maps, the shorter physical dimension determines whether regional variation is enabled. The width sets the longitude period so changing the height alone does not stretch the soil pattern.

Tundra has no relief. Other cold land has no volcanoes, no hills at first, and keeps only its tallest ridges as mountains, with a higher bar on compact maps. The client draws mountains far from the equator with snow.

Upland refinement opens passes and thins interiors before shaping biome boundaries. Late decorative hills share the same local density limit. A compact world with no hills or mountains can start a foothill formation on two connected warm slopes. Lowland smoothing follows the last slope edits.

Strategic placement tries local relocation, then searches within eight and sixteen steps. It plans moves before applying them and checks at most 256 destination choices per candidate site per radius. Deposits retain legal habitat, land or water placement, and spacing.

When a single capital cannot move clear of its neighbor, Genesis can try up to 40 destinations per seat within twelve land steps. It prefers an eight-step land route, with a six-step map distance as a fallback for tightly packed pairs. If a capital still has no productive expansion site, Genesis may clear one forest on grassland outside all capital radii. The clearing must spare resources, huts and rivers and must preserve the other seats’ expansion counts. These searches are bounded and cannot guarantee a solution on every map.

## Reading the sweep

Each world must pass terrain, drainage, resource spacing, landform, land budget and start checks. The selected worlds must have all eight strategic types, disjoint city radii, at least six map steps between capitals and at least one productive expansion option per capital. Separate tests exercise known Tiny failures and check regional variation directly on uniformly watered ground.

Each size and landform has its own 33-seed reference means in [quality.rs](../crates/civcraft-mapgen/src/mapgen/genesis/tests/quality.rs). Each map has equal weight. The limits below are deviations in percentage points, except for cramped starts, which use an absolute percentage of capitals.

| Measure | Full panel | Fast sample |
| --- | ---: | ---: |
| Hills and mountains as a share of land | ±1.5 | ±3 |
| River tiles as a share of land | ±2 | ±4 |
| Regional contrast | ±2 | ±4 |
| East–west contrast | ±1.5 | ±3 |
| Uniform samples | Up to +2 | Up to +4 |
| Starts with fewer than three productive expansion options | At most 5% | At most 5% |

Sample 5-column by 9-row windows every three columns and four rows, wrapping longitude. Keep windows with at least 23 land tiles. Contrast is the population standard deviation of the percentage of land with plains or desert soil. East–west contrast averages that statistic within latitude bands with multiple samples. This catches maps that vary only from pole to equator. A uniform sample has over 90% plains or desert soil, or over 70% forest or jungle.

These bands catch large regressions. For smaller changes, compare paired seeds, inspect extreme regions in both terrain sets and repeat on fresh seeds. A higher contrast score can also mean excessive biome blocks. Review it alongside uniformity and starting conditions.
