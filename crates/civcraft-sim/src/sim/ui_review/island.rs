//! Authored terrain for the island example. Coordinates use the staggered
//! world grid (two horizontal units per tile, odd rows shifted right).
use super::{ReviewFixture, Terrain, TerrainBase};

// First occupied column and west-to-east terrain, starting at row 7.
const ROWS: &[(i32, &str)] = &[
    (29, "tt"),
    (26, "tttt"),
    (25, "tntnt"),
    (26, "ttntnn"),
    (25, "tntnnfn"),
    (24, "ttsnfnfn"),
    (25, "tnssfnnf"),
    (24, "thfmsffg"),
    (25, "hfmmffg...p"),
    (26, "ghfmhfgpppp"),
    (25, "hhgfmmfgppp"),
    (24, "ggffmmhfpppd"),
    (25, "hggfhmhfgpdd"),
    (26, "gffgfmhhppdd"),
    (25, "hffgghmhpdddd"),
    (24, "hhgffghppdddd"),
    (23, "ggfggfgppdddd"),
    (24, "gffgggpppdddd"),
    (25, "hhgfgpppddddd"),
    (24, "gffggfgppddd"),
    (25, "ggffgfgppddd"),
    (24, "hgfgggwgppdd"),
    (25, "fggfghwwppd"),
    (26, "gffgwwwgpg"),
    (25, "jggfgwwgwg"),
    (24, "jjghggw.wf"),
    (25, "jjhjg...gg"),
    (24, "jjvgj....g"),
    (25, "jggjf...g"),
    (24, "gjjjg"),
    (25, "jjjg"),
    (28, "jj"),
    (29, "g"),
];

// Rows 8–36 of the reference island. Capitals mark irrigated fields.
const REFERENCE: &[(i32, &str)] = &[
    (30, "n..ntn"),
    (29, "nnhhttt"),
    (28, "nnhhshh"),
    (27, "tnhhmhhht"),
    (26, "tnfhmmsmht"),
    (27, "gnchmmssh"),
    (28, "ghhmmsmm"),
    (29, "hchmmsms"),
    (30, "fGghmhshg"),
    (29, "fGGggghhhg"),
    (28, "gGGgggugjj"),
    (29, "GGGgggggjj"),
    (30, "GGGfgugjjj"),
    (31, "Ggfffggjj"),
    (30, "ggffffggjg"),
    (29, "gfwwfPf"),
    (30, "fwwfbpp"),
    (31, "fwwfbP"),
    (30, "fgwwbPp"),
    (29, "gwwbbPp"),
    (30, "dwwbbP.j"),
    (29, "dpwwpP..j"),
    (30, "dpwppp.j"),
    (31, "uwpud"),
    (30, "ddwddd"),
    (31, "dDDDd"),
    (32, "dddd"),
    (31, "dddd"),
    (34, "d.d"),
];

impl ReviewFixture<'_> {
    pub fn island(&mut self, reference: bool) {
        self.terrain_layers(false);
        let sim = &mut *self.0;
        let wrap = sim.map_wrap;
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Ocean;
            tile.base_terrain = TerrainBase::Ocean;
        }
        let (rows, first) = if reference { (REFERENCE, 8) } else { (ROWS, 7) };
        for (row, &(start, line)) in rows.iter().enumerate() {
            let y = row as i32 + first;
            assert_eq!(start % 2, y % 2);
            for (i, ch) in line.chars().enumerate() {
                use TerrainBase::{Grassland, Plains, Tundra};
                let tile = sim.tile_mut(start / 2 + i as i32, y);
                (tile.terrain, tile.base_terrain) = match ch.to_ascii_lowercase() {
                    '.' => continue,
                    'c' => (Terrain::Hills, Grassland),
                    'u' => (Terrain::Grassland, Grassland),
                    't' => (Terrain::Tundra, Tundra),
                    'n' => (Terrain::Forest, Tundra),
                    's' => (Terrain::Mountains, Tundra),
                    'm' => (Terrain::Mountains, Grassland),
                    'h' => (Terrain::Hills, Grassland),
                    'f' => (Terrain::Forest, Grassland),
                    'b' => (Terrain::Forest, Plains),
                    'g' => (Terrain::Grassland, Grassland),
                    'j' => (Terrain::Jungle, Grassland),
                    'v' => (Terrain::Volcano, Grassland),
                    'p' => (Terrain::Plains, Plains),
                    'd' => (Terrain::Desert, TerrainBase::Desert),
                    'w' => (Terrain::Marsh, Grassland),
                    _ => unreachable!(),
                };
                tile.irrigation = ch.is_ascii_uppercase();
                tile.hut = ch == 'u';
                tile.mine = ch == 'c';
            }
        }
        // Expand one ring at a time so all land meets shallow water.
        for (terrain, base) in [
            (Terrain::Coast, TerrainBase::Coast),
            (Terrain::Sea, TerrainBase::Sea),
        ] {
            for i in 0..sim.tiles.len() {
                let (x, y) = wrap.position(i);
                if sim.tiles[i].terrain == Terrain::Ocean
                    && wrap.eight_way_neighbors(x, y).any(|(a, b)| {
                        let t = sim.tiles[wrap.index(a, b)].terrain;
                        !t.is_water() || (terrain == Terrain::Sea && t == Terrain::Coast)
                    })
                {
                    sim.tiles[i].terrain = terrain;
                    sim.tiles[i].base_terrain = base;
                }
            }
        }
        // A junction is specified by its west tile. Each diagonal
        // step records both banks, including the shoreline outlet.
        let mut river = |mut gx: i32, mut y: i32, steps: &str| {
            assert_eq!((gx + y) % 2, 0);
            for step in steps.split_whitespace() {
                let (dx, dy, dir) = match step {
                    "SE" => (1, 1, 5),
                    "SW" => (-1, 1, 3),
                    "NE" => (1, -1, 7),
                    "NW" => (-1, -1, 1),
                    _ => unreachable!(),
                };
                for (col, row, d) in [(gx + 1 + dx, y, dir), (gx + 1, y + dy, dir ^ 4)] {
                    let tile = sim.tile_mut(col / 2, row);
                    tile.river_edges |= 1 << d;
                    tile.river = !tile.terrain.is_water();
                    if tile.terrain == Terrain::Desert {
                        tile.terrain = Terrain::FloodPlains;
                    }
                }
                gx += dx;
                y += dy;
            }
        };
        if reference {
            river(
                36,
                16,
                "SW SE SE SW SE SE SW SE SE SW SE SW SE SW SW SE SW SW NW SW NW NW NW NW NW NW NW",
            );
            river(40, 16, "SE SE SE SE SE SE SE");
            river(28, 20, "SE SE SE SE SE SW SE SW SW SE SW");
            use super::Resource;
            for (gx, y, resource) in [
                (36, 20, Resource::Cattle),
                (44, 22, Resource::Wine),
                (44, 26, Resource::Fish),
                (45, 33, Resource::Whales),
            ] {
                sim.tile_mut(gx / 2, y).resource = Some(resource);
            }
        } else {
            river(34, 22, "SE SE NE SE NE NE SE SE NE SE SE NE SE SE");
        }
        self.reveal_all_tiles();
    }
}

impl ReviewFixture<'_> {
    /// Row-major review map. Every tile has a biome letter and two hex digits
    /// for the river edges. Capitals on the four farm soils mean irrigation.
    pub fn terrain_showcase(&mut self, data: &str) {
        self.terrain_layers(false);
        use Terrain as T;
        use TerrainBase as B;
        let mut records = data.split_whitespace();
        for tile in &mut self.0.tiles {
            let record = records.next().expect("incomplete terrain showcase");
            let code = record.as_bytes()[0];
            (tile.terrain, tile.base_terrain) = match code.to_ascii_lowercase() {
                b'o' => (T::Ocean, B::Ocean),
                b's' => (T::Sea, B::Sea),
                b'c' => (T::Coast, B::Coast),
                b'g' => (T::Grassland, B::Grassland),
                b'a' => (T::GrasslandShield, B::Grassland),
                b'p' => (T::Plains, B::Plains),
                b'd' => (T::Desert, B::Desert),
                b't' => (T::Tundra, B::Tundra),
                b'r' => (T::FloodPlains, B::Desert),
                b'f' => (T::Forest, B::Grassland),
                b'b' => (T::Forest, B::Plains),
                b'n' => (T::Forest, B::Tundra),
                b'j' => (T::Jungle, B::Grassland),
                b'w' => (T::Marsh, B::Grassland),
                b'h' => (T::Hills, B::Grassland),
                b'm' => (T::Mountains, B::Grassland),
                b'v' => (T::Volcano, B::Grassland),
                b'z' => (T::Volcano, B::Tundra),
                b'i' => (T::Mountains, B::Tundra),
                _ => panic!("unknown terrain {record}"),
            };
            tile.irrigation = code.is_ascii_uppercase();
            tile.river_edges = u8::from_str_radix(&record[1..], 16).unwrap();
            tile.river = tile.river_edges != 0 && !tile.terrain.is_water();
        }
        assert!(records.next().is_none());
        self.reveal_all_tiles();
    }
}

impl ReviewFixture<'_> {
    /// Hide starting units and fog for a terrain-only capture. Check the
    /// actual simulation tiles against the unmodified Genesis output.
    pub fn reveal_generated_world(&mut self, original: &[crate::world::GeneratedTile]) {
        self.0.units.clear();
        self.reveal_all_tiles();
        assert_eq!(self.0.tiles.len(), original.len());
        for (index, (tile, source)) in self.0.tiles.iter().zip(original).enumerate() {
            assert_eq!(
                (
                    tile.terrain,
                    tile.base_terrain,
                    tile.river,
                    tile.river_edges
                ),
                (
                    source.terrain,
                    source.base_terrain,
                    source.river,
                    source.river_edges
                ),
                "changed geography at tile {index}"
            );
        }
    }
}
