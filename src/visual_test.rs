//! Evidence for native visual QA. Drawing timings measure CPU submission only.
use macroquad::prelude::{Image, get_internal_gl, get_screen_data, miniquad::Backend};

pub(crate) fn capture_screen() -> Result<Image, &'static str> {
    // The desktop frame loop is running on Macroquad's render thread.
    let image = unsafe {
        if get_internal_gl().quad_context.info().backend == Backend::Metal {
            get_internal_gl().flush();
            let pixels = get_internal_gl().quad_context.read_screen_pixels()?;
            Image {
                width: pixels.width,
                height: pixels.height,
                bytes: pixels.rgba,
            }
        } else {
            get_screen_data()
        }
    };
    Ok(opaque_frame(image))
}

fn opaque_frame(mut image: Image) -> Image {
    // The window is opaque. Its RGB already includes fog and other overlays,
    // but framebuffer alpha can still be fractional after blending. Exporting
    // it would let viewers composite the finished frame a second time.
    for pixel in image.bytes.as_chunks_mut::<4>().0 {
        pixel[3] = 255;
    }
    image
}

#[test]
fn capture_preserves_rendered_colors_without_transparency() {
    let frame = opaque_frame(Image {
        width: 2,
        height: 1,
        bytes: vec![105, 104, 38, 198, 159, 160, 57, 255],
    });
    assert_eq!(frame.bytes, [105, 104, 38, 255, 159, 160, 57, 255]);
}

#[cfg(any(test, feature = "ui-review"))]
mod review;
#[cfg(any(test, feature = "ui-review"))]
pub(crate) use review::{UiReviewProfile, compare_capture};
