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

struct Layout {
    columns: usize,
    height: usize,
    // Page and origin of each native sprite, in native sheet order.
    cells: Vec<(usize, usize, usize)>,
}

impl Layout {
    fn source(&self, native: Rect) -> (usize, Rect) {
        let index = native.y as usize / self.height * self.columns + native.x as usize / WIDTH;
        let (page, x, y) = self.cells[index];
        (page, Rect::new(x as f32, y as f32, native.w, native.h))
    }
}

pub(super) struct AtlasSheet {
    pages: std::rc::Rc<[Texture2D]>,
    layout: Layout,
}

impl AtlasSheet {
    pub(super) fn source(&self, native: Rect) -> (&Texture2D, Rect) {
        let (page, rect) = self.layout.source(native);
        (&self.pages[page], rect)
    }

    pub(super) fn height(&self) -> usize {
        self.layout.cells.len() / self.layout.columns * self.layout.height
    }

    pub(super) fn width(&self) -> usize {
        self.layout.columns * WIDTH
    }

    pub(super) fn draw(&self, center: Vec2, size: Vec2, native: Rect) {
        let (texture, source) = self.source(native);
        draw_sprite(texture, center, size, source);
    }
}

pub(super) fn upload(sheets: Vec<Option<Sheet>>) -> Vec<Option<AtlasSheet>> {
    let (images, layouts) = pack(&sheets);
    let pages: std::rc::Rc<[_]> = images.iter().map(nearest_texture).collect();
    layouts
        .into_iter()
        .map(|entry| {
            entry.map(|layout| AtlasSheet {
                pages: pages.clone(),
                layout,
            })
        })
        .collect()
}

// Keep common sprites on the first page. Extended shoreline hills and the
// seventeenth railroad row can overflow even a completely filled 2048² page.
fn pack(sheets: &[Option<Sheet>]) -> (Vec<Image>, Vec<Option<Layout>>) {
    let mut layouts: Vec<_> = sheets
        .iter()
        .map(|s| {
            s.as_ref().map(|s| Layout {
                columns: s.columns,
                height: s.height,
                cells: Vec::with_capacity(s.columns * s.rows),
            })
        })
        .collect();
    let mut heights = Vec::new();
    let mut order: Vec<_> = sheets
        .iter()
        .enumerate()
        .filter_map(|(i, s)| s.as_ref().map(|s| (i, s)))
        .collect();
    order.sort_by_key(|(_, s)| (s.rows * s.columns > 64, s.height));
    let mut x = 0;
    let mut y = 0;
    let mut row_height = 0;
    for (i, sheet) in order {
        let layout = layouts[i].as_mut().unwrap();
        for _ in 0..sheet.columns * sheet.rows {
            if x == COLUMNS || row_height != sheet.height {
                x = 0;
                y += row_height;
                row_height = sheet.height;
            }
            if heights.is_empty() || y + row_height > 2048 {
                heights.push(0);
                y = 0;
            }
            let page = heights.len() - 1;
            heights[page] = y + row_height;
            layout.cells.push((page, x * WIDTH, y));
            x += 1;
        }
    }
    let stride = COLUMNS * WIDTH;
    let mut pages: Vec<_> = heights
        .into_iter()
        .map(|h| Image::gen_image_color(stride as u16, h as u16, BLANK))
        .collect();
    for (sheet, layout) in sheets.iter().zip(&layouts) {
        let (Some(sheet), Some(layout)) = (sheet, layout) else {
            continue;
        };
        let source = sheet.image.get_image_data();
        let pitch = sheet.image.width as usize;
        for (i, &(page, x, y)) in layout.cells.iter().enumerate() {
            let pixels = pages[page].get_image_data_mut();
            let sx = i % sheet.columns * WIDTH;
            let sy = i / sheet.columns * sheet.height;
            for row in 0..sheet.height {
                let from = (sy + row) * pitch + sx;
                let to = (y + row) * stride + x;
                pixels[to..to + WIDTH].copy_from_slice(&source[from..from + WIDTH]);
            }
        }
    }
    (pages, layouts)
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

    fn check_cells(sheets: &[Option<Sheet>], expected_pages: usize) {
        let (pages, layouts) = pack(sheets);
        assert_eq!(pages.len(), expected_pages);
        assert!(pages.iter().all(|p| p.width == 2048 && p.height <= 2048));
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
                    let (i, packed) = layout.as_ref().unwrap().source(native);
                    let page = &pages[i];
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
    fn extended_land_pages_preserve_rgba() {
        let mut sheets: Vec<_> = OVERLAYS
            .iter()
            .enumerate()
            .map(|(i, &(_, _, w, h, cell))| Some(marked_sheet(i as u8, w, h, cell)))
            .collect();
        sheets.push(Some(marked_sheet(17, 384, 384, 64)));
        sheets[2] = Some(marked_sheet(2, 2048, 1152, 72));
        sheets[16] = Some(marked_sheet(16, 2048, 1152, 72));
        sheets[3] = Some(marked_sheet(3, 512, 416, 104));
        check_cells(&sheets, 3);
    }

    #[test]
    fn routes_water_and_missing_sheets_preserve_native_indices() {
        check_cells(
            &[
                Some(marked_sheet(0, 2048, 1024, 64)),
                Some(marked_sheet(1, 2048, 1024, 64)),
            ],
            1,
        );
        check_cells(
            &[
                Some(marked_sheet(0, 2048, 1024, 64)),
                Some(marked_sheet(1, 2048, 1088, 64)),
            ],
            2,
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
            1,
        );
        assert!(pack(&[None, None]).0.is_empty());
    }
}
