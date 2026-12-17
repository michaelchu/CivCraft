# Generated terrain proof of concept

Run from the app directory with CIVCRAFT_SOURCE_DIR set to the Civ III installation. Only the second command needs a desktop session.

```sh
cargo run --offline --release --features desktop-audio,ui-review --example island_art
cargo run --offline --release --features desktop-audio,ui-review --example island -- generated.png target/island-art
cargo test --offline --release --features desktop-audio,ui-review --example island_art
```

The compiler builds 32 terrain sheets by default and 33 for the playable pack. To refresh the playable pack in `data/tilesets/civcraft` from the reference artwork, run

```sh
cargo run --offline --release --features desktop-audio,ui-review --example island_art -- --package
```

The game loads this directory with `--tileset civcraft`. CivCraft uses the same installed resource icons and shadows as the original Civ III tileset. The renderer uses the installed Civ III Terrain/tnt.pcx for bonus grassland shields and food icons. Rebuilding removes the obsolete Terrain/tnt.png from the generated output.

The capture uses the regular world painter with seed 42 and a fixed layout from crates/civcraft-sim/src/sim/ui_review/island.rs. Omit the art directory to compare with the installed tileset. Set CIVCRAFT_MEDIA_TRACE=1 to log resolved paths. The theme is opt-in. Other assets, including roads, buildings, units and interface elements, still load from the installation.

## Sheet coverage

| Sheet family | Sheets | Populated cells |
| --- | ---: | ---: |
| Ground and water | 9 | 729 |
| Polar edges | 1 | 32 |
| Hills, mountains and volcanoes | 12 | 322 |
| Vegetation and marsh | 4 | 204 |
| Rivers and floodplains | 3 | 45 |
| Irrigation | 4 | 64 |

Each relief sheet uses 16 connectivity masks, in NW, NE, SW, SE bit order. Hills use 128 × 72 cells. Both packaged open hill sheets group the 16 shapes into blocks by water mask in the same bit order. Each edge can face water, connected relief or open land, giving 81 valid combinations. The slope fades before the beach on water-facing edges. Open hills use the plains or grassland artwork when that terrain covers a majority of known open land edges. Otherwise the original soil determines the artwork. The ground under the transparent fringe follows the same choice for themes with a hills-plains entry. This affects drawing only. The capture audit counts the underlying 16 shapes. Mountains and volcanoes use 128 × 88 cells with the base anchored near the bottom. Variants combine shared paintings, distinct ridge connections and biome-specific vegetation. The renderer selects subsets of the vegetation rows and columns. The compiler fills the remaining slots, too. River index zero is intentionally transparent on all three sheets.


## Ridge and shore artwork

The lower half of links.png supplies volcano saddles. Mountain profiles use heights from 60 to 84 pixels before edge blending. The upper quarter of each painting fills the top sixth of the sprite to broaden the summit while keeping the base fixed. After resizing, local contrast at one and four pixels brings out fractures while preserving silhouettes and bright snow. The snow line scales with each summit. The mountain bases use a narrow irregular band of scree with patches of grass and a 3.5 pixel transparency transition. Each peak sits on its matching hill mask. For each uphill connection the foreground mountain projects a tapered rock flank across the previous row’s foot. Unlinked sides stay grassy. The shared connectivity mask covers hills, mountains and volcanoes. Hills use a narrow, irregular grass fringe around opaque slopes. The compiler lifts shadows and breaks up the upper edge of shared hill sprites where they project onto lighter terrain. Foreground edges retain the narrow fringe. Uphill connections taper on the outer side to leave the previous row’s rock face visible. Hill and mountain neighbors use the same connectivity bits.

The reference pack uses four scales of terrain noise for points, inlets, coves and fine shoreline detail. Straight shore segments also get an offset bay or headland that tapers to zero at each end. Surface ripples affect texture only. The wide beach variants shift the grass line farther than the waterline. The displacement tapers at shared diamond edges. Variable-width dry sand, damp sand and broken surf follow the contour. The default pack samples shore.png along the local coastline, using the land and water weights to place dry sand, wet sand, surf and shallows. No rocks are stamped onto the beach. The earlier accents.png is retained only for historical reference.

For direct comparison, open shots/island/compare-v2-v3.html next to terrain-v2.png and terrain-v3.png. All three are local review outputs in the ignored shots directory.

## Reference island

Use the optional reference flag for both commands to load the second, hand-authored map and its matching art. The original example still uses the V3 island by default.

```sh
cargo run --offline --release --features desktop-audio,ui-review --example island_art -- --reference
cargo run --offline --release --features desktop-audio,ui-review --example island -- shots/island/ledges.png target/reference-art --reference
```

The second view uses a 1006 × 628 logical viewport, a cooler palette, shaded relief, farm strips, three river paths and an offshore island. Both packs leave huts and buildings to the installed game. Use a fresh output directory when upgrading from the experimental pack with settlement overrides. The loader can still find old PNGs by filename.

## Reference island variation counts

A seed 42 capture counted unique selections at the world painter's ground queue and overlay draws, including viewport padding. Repeated frames count once. Ground counts refer to junctions surrounded on all four sides by the same terrain. A further 221 distinct mixed junction and variant combinations supply transitions, including most of the narrow sea and coast bands.

| Terrain | Selected | Available |
| --- | ---: | ---: |
| Grassland | 19 | 20 |
| Plains | 3 | 3 |
| Desert | 3 | 3 |
| Tundra | 1 | 1 |
| Coast | 1 | 6 |
| Sea | 1 | 81 |
| Ocean | 80 | 81 |
| Polar front | 15 | 32 |
| Hills | 16 | 48 |
| Mountains | 15 | 64 |
| Volcanoes | 0 | 64 |
| Forest including pines | 27 | 92 |
| Jungle | 11 | 20 |
| Marsh | 7 | 18 |
| Floodplains | 9 | 15 |
| River delta | 9 | 15 |
| Mountain river | 5 | 15 |
| Irrigation | 12 | 64 |
| Terrain yield details (installed) | 0 | 18 |

Only the northern ice front appears here. Solid ice reuses mirrored artwork. Relief counts combine 16 neighbor masks with each supported sheet. The island uses 8 bare and 7 snowy mountain cells, plus 13 bare and 3 wooded hill cells. Vegetation counts follow the row and column ranges in overlay_cell. Of the 204 filled vegetation and marsh slots, 130 are selectable. Many variations share source paintings.

## Expanded terrain artwork

The compiler alternates eroded grassy peaks from crags.png with more open alpine groups from cirques.png. Each 4×4 painting has eight bare clusters followed by eight snowy variants. Each sheet of mountain overlays uses all 16 profiles. The summits stay centered while lower foothills overlap neighboring tiles. The compiler samples 16 crests in uplands.png. Each pair of connected hills shares a patch of terrain at the saddle. The previous foothills.png is retained for comparison. groves.png doubles the number of tree clusters per vegetation group from four to eight. Selection is deterministic and uses the existing renderer slots.

### Built-in image generation prompts

**massifs.png**

Create a transparent square 4 by 4 game sprite sheet. Exactly 16 isolated cutouts centered individually in equal invisible square cells with transparent gutters, 4 per row. Mountain massifs. Top two rows eight bare warm grey granite ranges with olive scree bases. Bottom two rows eight similar ranges with broken brilliant white snow on upper third. EACH row mix asymmetric spires, broad blocky fractured cliffs, twin horns, sweeping knife edge ridges. Different skyline each. Painterly detailed realistic dithered isometric historical strategy map art, viewed from above at 30 degrees, sun from upper left, crisp high contrast, natural muted palette, each object wider than tall. No text, grid, borders, bases, outlines, sky or background.

**foothills.png**

Create a transparent square 4 by 4 game sprite sheet. Exactly 16 isolated cutouts centered individually in equal invisible square cells with transparent gutters, 4 per row. Low rolling grassy hills. Every cell very different silhouette: sweeping offset curving ridges, overlapping hummocks, elongated whale backs, double grassy summits. Fine grass, mossy olive and yellow green sunlit ridges, deep olive shaded folds, occasional small exposed stone. No trees. Irregular feathered edges. Painterly detailed realistic dithered isometric historical strategy map art, viewed from above at 30 degrees, sun from upper left, crisp high contrast, natural muted palette, each object wider than tall. No text, grid, borders, bases, outlines, sky or background.

**groves.png**

Create a transparent square 4 by 4 game sprite sheet. Exactly 16 isolated cutouts centered individually in equal invisible square cells with transparent gutters, 4 per row. Clumps of trees. Row one temperate olive green deciduous groves. Row two dry ochre-green woodland. Row three deep green alpine conifer stands. Row four dense tropical jungle with spreading palm trees. Each cell a different irregular cluster of 5 to 10 trees with visible trunks, varying heights. No ground. Painterly detailed realistic dithered isometric historical strategy map art, viewed from above at 30 degrees, sun from upper left, crisp high contrast, natural muted palette, each object wider than tall. No text, grid, borders, bases, outlines, sky or background.

## River bends

The reference pack uses two channel shapes for each two-arm junction, with fixed edge midpoints and tangents. Floodplain banks follow the delta sheet, which the world painter selects for multi-arm floodplain channels. The fixture and river network stay unchanged.

The reference channel width varies along each curve and returns to a 1.65 pixel half-width at the joins. Headwaters taper and confluences widen. Short cutbacks and asymmetric forks follow the scale of the base game’s deltaRivers.pcx and mtnRivers.pcx. Patches of silt and reflected sky cross the channel. The original PCXs are visual references only. Narrow side channels fan out at mouths and on floodplains, with occasional braided lowland bends on the delta sheet. Translucent banks and floodplain edges let the underlying terrain show through. These are sprite effects independent of simulated river flow.

**uplands.png**

Original seamless texture painting of a continuous landscape of wild grassy foothills for a vintage isometric strategy game. Square image completely filled edge to edge with an unbroken carpet of adjoining irregular hilly terrain. Orthographic aerial view from about 48 degrees looking down, no horizon or sky. About 8 to 10 uneven main grassy hilltops across the entire width of the picture and 12 to 14 from back to front. Offset clusters of broad lumpy rounded knolls softly merging into one another, short spurs, uneven saddle passes, occasional deep shaded clefts, asymmetric compact hills, some steeper slopes. Diffuse sunlight from top right, soft dark olive shadows on left faces. Finely mottled muted yellow-olive and moss green grass, patches of dry ochre, tiny low scrub and granular weathered earth speckle, detailed naturalistic painterly realism, moderately strong value contrast. No striping or parallel ridgelines, no regular spacing, no dunes, no pointed peaks, no terracing, no individual isolated objects, no trees, no rocks, no buildings, no roads, no rivers, no tiles, no outlines, no borders or gaps or text. Uniform scale from top to bottom.

The four single-arm reference delta sprites use one continuous channel from the inland midpoint to the opposite edge. The river widens and picks up the shallows' color before fading into the coast.

## Expanded forests, jungle and marshes

The reference compiler combines woods.png and groves.png with woodlands.png and rainforest.png. The four families each have 16 source clusters. The forest and jungle overlays place smaller overlapping clusters around several unevenly spaced centers. They draw the rear crowns first, leave gaps between pine stands and pull roots inward on coastal rows. Wetlands.png supplies eight pools and eight reed clusters. The final tint weight for these overlays is 0.21. Wooded relief sprites cluster smaller trees around the foot of each slope and leave room for linked ridges.

### Built-in image generation prompts

**woodlands.png**

Original vintage isometric strategy game terrain overlay sprite sheet. Square 4x4 transparent PNG, exactly 16 separate cutouts evenly centered on four evenly spaced rows of four. Equal invisible square cells each with ample transparent padding, no overlap. TOP TWO ROWS 8 distinct temperate broadleaf groves. Each irregular cluster of 3-6 individual trees, oak, birch, elm and poplar. Mix vibrant cool leafy greens, dark pine greens, mossy olive, lime and golden highlights within EACH grove. BOTTOM TWO ROWS 8 distinct dry plains woodlands, more open clusters of 3-5 trees with exposed trunks, tall sparse leafy crowns, irregular savanna trees, a mix of dusty sage, olive, muted gold, umber and pale yellow-green. Vary heights, spreading, narrow, and round crowns. No ground. Fine realistic painterly pixel textures, high local contrast, sun from upper left, orthographic view from 35 degrees above, readable miniature silhouettes. No hard outlines or cast shadows, no ground discs, no background, no lines or labels.

**rainforest.png**

Original vintage isometric strategy game terrain overlay sprite sheet. Square 4x4 transparent PNG, exactly 16 separate cutouts evenly centered on four evenly spaced rows of four. Equal invisible square cells each with ample transparent padding, no overlap. TOP TWO ROWS 8 distinct boreal conifer stands of 4-7 trees each, mixed blue spruce, fir, yellow larch, varying spire heights, forest green with silvery sage-green, warm olive tips. BOTTOM TWO ROWS 8 distinct lush tropical jungle groves with recognizable fan palms and very tall bending coconut palms surrounded by dense wide emerald green leafy rainforest canopies. Deep jade shadow to chartreuse highlights. Different tree heights, shapes and arrangements in every cluster. No ground. Fine realistic painterly pixel textures, high local contrast, sun from upper left, orthographic view from 35 degrees above, readable miniature silhouettes. No hard outlines or cast shadows, no ground discs, no background, no lines or labels.

**wetlands.png**

Original vintage isometric strategy game terrain overlay sprite sheet. Square 4x4 transparent PNG, exactly 16 separate cutouts evenly centered on four evenly spaced rows of four. Equal invisible square cells each with ample transparent padding, no overlap. TOP TWO ROWS 8 different low flat patches of freshwater marsh. Each patch an irregular broken network of multiple small blue-green water pools separated by olive grassy hummocks, scattered sedge, a few thin stands of yellow reeds. Water is visibly blue and takes up 60% of each patch. Broad flattened oval footprints 2:1, edges broken up. No enclosing banks. BOTTOM TWO ROWS 8 isolated low tufts of marsh plants, irregular scattered clusters of short sedge, reeds, bulrush and golden-green grasses with some ochre and silvery olive. NO water in these lower two rows. No trees. No rocks. Fine realistic painterly pixel textures, high local contrast, sun from upper left, orthographic view from 35 degrees above, readable miniature silhouettes. No hard outlines or cast shadows, no ground discs, no background, no lines or labels.

## Weathered mountain profiles

The reference tint follows an irregular snowline influenced by the painted snow. Uplands.png supplies grassy patches along the lower slopes. The renderer still selects one sprite per mask and climate, so identical neighborhoods can repeat.

### Built-in image generation prompts

**granite.png**

A square transparent game sprite sheet. Exactly sixteen isolated individual natural mountain massifs in a strict 4x4 array, four per row, centered in equal invisible square cells with clear transparent gutters. Bare mountains. Warm gray, weathered granite and limestone with small olive grass patches on low talus slopes. Absolutely no snow. Vintage realistic isometric strategy map style, slightly elevated view, finely textured painterly realism for tiny landscape sprites, strong side light from upper left. Each massif is 1.5 times wider than tall with irregular rounded worn tops and very steep sides, natural organic asymmetry. Each sprite has a UNIQUE broad skyline. Row one: sprawling granite domes with uneven shoulders. Row two: eroded broad craggy summits with cirques and flanking buttresses. Row three: elongated sloping ridges rising to one side with deep ravines, rounded high points. Row four: irregular overlapping alpine mountains with rolling ridgelines and blunt folded summits. Avoid triangular peaks, needles, pyramids, spires, cones, volcanoes, flat tabletops, regular patterns and vertical striping. Isolated cutouts, no ground base, no sky or scenery, no trees, no cast shadows, no text or grid lines.

**alpine.png**

A square transparent game sprite sheet. Exactly sixteen isolated individual natural mountain massifs in a strict 4x4 array, four per row, centered in equal invisible square cells with clear transparent gutters. Snow capped mountains. Warm gray granite and limestone, asymmetric patches of bright white and blue-gray glacial snow on the upper third of each mountain, following gullies with exposed scattered rock outcrops. Bare olive gray scree at the foot. Vintage realistic isometric strategy map style, slightly elevated view, finely textured painterly realism for tiny landscape sprites, strong side light from upper left. Each massif is 1.5 times wider than tall with irregular rounded worn tops and very steep sides, natural organic asymmetry. Each sprite has a UNIQUE broad skyline. Row one: sprawling granite domes with uneven shoulders. Row two: eroded broad craggy summits with cirques and flanking buttresses. Row three: elongated sloping ridges rising to one side with deep ravines, rounded high points. Row four: irregular overlapping alpine mountains with rolling ridgelines and blunt folded summits. Avoid triangular peaks, needles, pyramids, spires, cones, volcanoes, flat tabletops, regular patterns and vertical striping. Isolated cutouts, no ground base, no sky or scenery, no trees, no cast shadows, no text or grid lines.

## Terrain showcase

The showcase uses seed 42 and a 120 × 240 staggered world. Run these commands from the app directory on a 2× display with desktop readback enabled. The capture joins 80 frames per view at 128 × 64 pixels per diamond. Allow about 1.5 GiB for the full images and viewer tiles.

```sh
cargo build --offline --release --features desktop-audio,ui-review --example island --example island_art
target/release/examples/island_art --reference
python3 -B examples/island/showcase.py
python3 -B examples/island/fallback.py
target/release/examples/island shots/showcase/world.png target/reference-art --showcase
target/release/examples/island shots/showcase/yields.png target/reference-art --showcase --yields
target/release/examples/island shots/showcase/fallback.png target/reference-art --showcase
python3 -B examples/island/audit.py
```

Open shots/showcase/index.html locally. Keep the three frame folders and their overview images beside the HTML. Pick a terrain family, then use the arrows to step through examples. Coordinates are zero-based. Ground junctions list the north, east, south and west corners followed by the variant number. The TSV logs contain a map pixel location for each selection, excluding viewport padding.

The fixture assigns terrain, irrigation and river edges. The game chooses the art. Native targets cover the four soils plus coast and the three water depths, including wide beaches, alternate sheets and depth variations. The separate fallback view deliberately skips coastal shelves to test unusual land and deep water contacts. Glacier uses the tundra ground path and the polar front is counted separately. The audit checks sprite selections, not every combination of stacked layers or runtime reflections. A foreground object can obscure a selected cell. The six forest and jungle relief cells with all four links require a vegetation neighbor that cannot exist. Another 74 painted vegetation and marsh slots lie outside the selector ranges.

## Small Genesis world

Run on the same 2× desktop. For each Small map review, render the generated terrain, Snoopy’s Greener and original Civ III in that order with the same settings.

```sh
sh examples/island/small.sh shots/genesis/small
```

This calls generate_for_map_size with game seed 42, the Small preset and default world settings. No authored map is loaded. The capture hides starting units and reveals fog, then checks the terrain, base terrain, river flag and river edge bits against all 3,200 generated tiles before drawing. The full PNG uses 128 × 64 diamonds. The overview and selection log sit beside it.
