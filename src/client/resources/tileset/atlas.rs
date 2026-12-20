//! Repack native terrain cells without changing the painter's submission order.
use super::{
    WIDTH,
    sprite::{draw_sprite, nearest_texture},
};
use crate::client::{BLANK, Image, Rect, Texture2D, Vec2};

const COLUMNS: usize = 16;

pub(super) struct Sheet {
    image: Image,
    columns: usize,
    rows: usize,
    height: usize,
}

impl Sheet {
    // Themes may supply larger images. Only pack the declared sprite grid.
    pub(super) fn new(image: Image, width: u16, height: u16, cell_height: usize) -> Self {
        Self {
            image,
            columns: width as usize / WIDTH,
            rows: height as usize / cell_height,
            height: cell_height,
        }
    }
}

#[derive(Clone, Copy)]
struct Layout {
    top: usize,
    first: usize,
    columns: usize,
    height: usize,
}

impl Layout {
    fn position(self, index: usize) -> (usize, usize) {
        let slot = self.first + index;
        (
            slot % COLUMNS * WIDTH,
            self.top + slot / COLUMNS * self.height,
        )
    }

    fn source(self, native: Rect) -> Rect {
        let index = native.y as usize / self.height * self.columns + native.x as usize / WIDTH;
        let (x, y) = self.position(index);
        Rect::new(x as f32, y as f32, native.w, native.h)
    }
}

pub(super) struct AtlasSheet {
    pub(super) texture: Texture2D,
    layout: Layout,
}

impl AtlasSheet {
    pub(super) fn source(&self, native: Rect) -> Rect {
        self.layout.source(native)
    }

    pub(super) fn draw(&self, center: Vec2, size: Vec2, native: Rect) {
        draw_sprite(&self.texture, center, size, self.source(native));
    }
}

pub(super) fn upload(sheets: Vec<Option<Sheet>>) -> Vec<Option<AtlasSheet>> {
    let (image, layouts) = pack(&sheets);
    let texture = image.as_ref().map(nearest_texture);
    layouts
        .into_iter()
        .map(|entry| {
            entry.map(|layout| AtlasSheet {
                texture: texture.as_ref().expect("populated atlas").clone(),
                layout,
            })
        })
        .collect()
}

fn pack(sheets: &[Option<Sheet>]) -> (Option<Image>, Vec<Option<Layout>>) {
    let mut layouts = vec![None; sheets.len()];
    let mut top = 0;
    let heights: std::collections::BTreeSet<_> =
        sheets.iter().flatten().map(|s| s.height).collect();
    for height in heights {
        let mut first = 0;
        for (i, sheet) in sheets.iter().enumerate() {
            let Some(sheet) = sheet else { continue };
            if sheet.height != height {
                continue;
            }
            layouts[i] = Some(Layout {
                top,
                first,
                columns: sheet.columns,
                height,
            });
            first += sheet.columns * sheet.rows;
        }
        top += first.div_ceil(COLUMNS) * height;
    }
    if top == 0 {
        return (None, layouts);
    }
    assert!(top <= 2048, "native terrain atlas exceeds page height");
    let stride = COLUMNS * WIDTH;
    let mut page = Image::gen_image_color(stride as u16, top as u16, BLANK);
    let pixels = page.get_image_data_mut();
    for (sheet, layout) in sheets.iter().zip(&layouts) {
        let (Some(sheet), Some(layout)) = (sheet, layout) else {
            continue;
        };
        let source = sheet.image.get_image_data();
        let pitch = sheet.image.width as usize;
        for i in 0..sheet.rows * sheet.columns {
            let (x, y) = layout.position(i);
            let sx = i % sheet.columns * WIDTH;
            let sy = i / sheet.columns * sheet.height;
            for row in 0..sheet.height {
                let from = (sy + row) * pitch + sx;
                let to = (y + row) * stride + x;
                pixels[to..to + WIDTH].copy_from_slice(&source[from..from + WIDTH]);
            }
        }
    }
    (Some(page), layouts)
}

#[cfg(test)]
mod tests {
    use super::super::overlays::OVERLAYS;
    use super::*;

    fn marked_sheet(id: u8, w: u16, h: u16, cell: usize) -> Sheet {
        // Include padding beyond the native grid and non-opaque alpha values.
        let mut image = Image::gen_image_color(w + 1, h + 1, BLANK);
        for (i, pixel) in image.get_image_data_mut().iter_mut().enumerate() {
            let x = i % (w as usize + 1);
            let y = i / (w as usize + 1);
            *pixel = [id, x as u8, y as u8, (x / 128 + 16 * (y / 64)) as u8];
        }
        Sheet::new(image, w, h, cell)
    }

    fn check_cells(sheets: &[Option<Sheet>], expected_height: u16) {
        let (page, layouts) = pack(sheets);
        let page = page.unwrap();
        assert_eq!((page.width, page.height), (2048, expected_height));
        for (sheet, layout) in sheets.iter().zip(layouts) {
            assert_eq!(sheet.is_some(), layout.is_some());
            let Some(sheet) = sheet else { continue };
            for row in 0..sheet.rows {
                for col in 0..sheet.columns {
                    let native = Rect::new(
                        (col * WIDTH) as f32,
                        (row * sheet.height) as f32,
                        WIDTH as f32,
                        sheet.height as f32,
                    );
                    let packed = layout.unwrap().source(native);
                    assert!(
                        packed.right() <= page.width as f32
                            && packed.bottom() <= page.height as f32
                    );
                    assert_eq!(
                        sheet.image.sub_image(native).bytes,
                        page.sub_image(packed).bytes
                    );
                }
            }
        }
    }

    #[test]
    fn every_land_cell_fits_one_page_and_preserves_rgba() {
        let mut sheets: Vec<_> = OVERLAYS
            .iter()
            .enumerate()
            .map(|(i, &(_, _, w, h, cell))| Some(marked_sheet(i as u8, w, h, cell)))
            .collect();
        sheets.push(Some(marked_sheet(16, 384, 64, 64)));
        check_cells(&sheets, 2016);
    }

    #[test]
    fn routes_water_and_missing_sheets_preserve_native_indices() {
        check_cells(
            &[
                Some(marked_sheet(0, 2048, 1024, 64)),
                Some(marked_sheet(1, 2048, 1024, 64)),
            ],
            2048,
        );
        check_cells(
            &[
                None,
                Some(marked_sheet(1, 512, 256, 64)),
                None,
                None,
                Some(marked_sheet(4, 512, 256, 64)),
                Some(marked_sheet(5, 512, 256, 64)),
            ],
            192,
        );
        assert!(pack(&[None, None]).0.is_none());
    }
}
