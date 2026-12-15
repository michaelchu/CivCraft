//! Wrapped midpoint displacement for local shelf variation.
use crate::mapgen::rank_field;
use crate::mapgen::{Generator, MapRng};
impl Generator {
    /// Genesis uses a wrapped midpoint field to vary the continental shelf.
    /// Algorithm source: Freeciv `server/generator/height_map.c` (GPL-2.0-or-later).
    pub(in crate::mapgen) fn shelf_detail_field(
        &self,
        rng: &mut MapRng,
        divisions: i32,
    ) -> Vec<i32> {
        let divisions = divisions.max(2);
        let width = self.wrap.width();
        let height = self.wrap.height();
        let xmax = width;
        let ymax = height - 1;
        let step = width + height;
        // Freeciv uses zero as the unset sentinel for shared midpoints.
        let mut values = vec![0; self.wrap.tile_count()];

        for x_current in 0..divisions {
            for y_current in 0..=divisions {
                let x = x_current * xmax / divisions;
                let y = y_current * ymax / divisions;
                let tile = self.wrap.index(x, y);
                values[tile] = rng.below(2 * step) - step;
            }
        }

        for x_current in 0..divisions {
            for y_current in 0..divisions {
                let xl = x_current * xmax / divisions;
                let yt = y_current * ymax / divisions;
                let xr = (x_current + 1) * xmax / divisions;
                let yb = (y_current + 1) * ymax / divisions;
                self.fractal_subdivide(&mut values, rng, step, xl, yt, xr, yb);
            }
        }

        for value in &mut values {
            *value = 8 * *value + rng.below(4) - 2;
        }
        rank_field(&mut values, 1000);
        values
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Recursive subdivision carries the height field, RNG, step, and rectangular bounds."
    )]
    /// Follows Freeciv's fractal midpoint subdivision.
    fn fractal_subdivide(
        &self,
        values: &mut [i32],
        rng: &mut MapRng,
        step: i32,
        xl: i32,
        yt: i32,
        xr: i32,
        yb: i32,
    ) {
        if xr - xl <= 0 || yb - yt <= 0 || (xr - xl == 1 && yb - yt == 1) {
            return;
        }
        let xmid = (xl + xr) / 2;
        let ymid = (yt + yb) / 2;
        let left = xl.rem_euclid(self.wrap.width());
        let right = xr.rem_euclid(self.wrap.width());
        let top_left = self.fractal_value(values, left, yt);
        let top_right = self.fractal_value(values, right, yt);
        let bottom_left = self.fractal_value(values, left, yb);
        let bottom_right = self.fractal_value(values, right, yb);
        let reduced_step = 2 * step / 3;

        self.set_fractal_value(values, rng, step, xmid, yt, (top_left + top_right) / 2);
        self.set_fractal_value(
            values,
            rng,
            step,
            xmid,
            yb,
            (bottom_left + bottom_right) / 2,
        );
        self.set_fractal_value(values, rng, step, xl, ymid, (top_left + bottom_left) / 2);
        self.set_fractal_value(values, rng, step, xr, ymid, (top_right + bottom_right) / 2);
        self.set_fractal_value(
            values,
            rng,
            step,
            xmid,
            ymid,
            (top_left + top_right + bottom_left + bottom_right) / 4,
        );

        self.fractal_subdivide(values, rng, reduced_step, xl, yt, xmid, ymid);
        self.fractal_subdivide(values, rng, reduced_step, xl, ymid, xmid, yb);
        self.fractal_subdivide(values, rng, reduced_step, xmid, yt, xr, ymid);
        self.fractal_subdivide(values, rng, reduced_step, xmid, ymid, xr, yb);
    }

    fn fractal_value(&self, values: &[i32], x: i32, y: i32) -> i32 {
        values[self.wrap.index(x, y)]
    }

    fn set_fractal_value(
        &self,
        values: &mut [i32],
        rng: &mut MapRng,
        step: i32,
        x: i32,
        y: i32,
        midpoint: i32,
    ) {
        let tile = self.wrap.index(x, y);
        // Freeciv evaluates the jitter before checking whether this midpoint
        // is shared or near a singular edge, so every invocation consumes a
        // map-stream draw even when its value is discarded.
        let jittered = midpoint + rng.below(step) - step / 2;
        if !self.is_polar_cap_tile(tile) && values[tile] == 0 {
            values[tile] = jittered;
        }
    }
}
