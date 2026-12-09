//! PCX decoding and team colouring for Civ III's indexed sheets.
use crate::client::Image;
use crate::client::asset_error::AssetResult;

pub(super) type UnitTeamPalette = [[u8; 3]; 256];
// OpenCiv3's PCX loader uses the same default palette transparency indices.
pub(super) const DEFAULT_PCX_TRANSPARENT_INDICES: [u8; 2] = [254, 255];
pub(super) const TERRITORY_PCX_TRANSPARENT_INDICES: [u8; 3] = [1, 254, 255];

pub(super) struct DecodedPcx {
    pub(super) width: u16,
    pub(super) height: u16,
    pub(super) indices: Vec<u8>,
    pub(super) palette: UnitTeamPalette,
}

/// Decode the 8-bit, one-plane, indexed RLE PCX form used by Civ III terrain mods.
pub(super) fn decode_pcx_indexed(bytes: &[u8]) -> AssetResult<DecodedPcx> {
    if bytes.len() < 897 || bytes[0] != 0x0a || bytes[2] != 1 || bytes[3] != 8 || bytes[65] != 1 {
        return Err("unsupported PCX: expected 8-bit, single-plane RLE image".into());
    }
    let le = |offset: usize| u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
    let xmin = le(4) as usize;
    let ymin = le(6) as usize;
    let xmax = le(8) as usize;
    let ymax = le(10) as usize;
    let width = xmax
        .checked_sub(xmin)
        .and_then(|v| v.checked_add(1))
        .ok_or("invalid PCX bounds")?;
    let height = ymax
        .checked_sub(ymin)
        .and_then(|v| v.checked_add(1))
        .ok_or("invalid PCX bounds")?;
    let bytes_per_line = le(66) as usize;
    if width == 0
        || height == 0
        || width > u16::MAX as usize
        || height > u16::MAX as usize
        || bytes_per_line < width
    {
        return Err("invalid PCX dimensions".into());
    }
    let palette_at = bytes.len() - 769;
    let palette = decode_pcx_palette(bytes)?;
    let pixel_count = width.checked_mul(height).ok_or("PCX dimensions overflow")?;
    let needed = bytes_per_line
        .checked_mul(height)
        .ok_or("PCX dimensions overflow")?;
    let mut raw_indices = Vec::with_capacity(needed);
    let mut cursor = 128;
    while raw_indices.len() < needed {
        if cursor >= palette_at {
            return Err("truncated PCX RLE data".into());
        }
        let value = bytes[cursor];
        cursor += 1;
        let (count, color) = if value & 0xc0 == 0xc0 {
            if cursor >= palette_at {
                return Err("truncated PCX run".into());
            }
            let count = (value & 0x3f) as usize;
            let color = bytes[cursor];
            cursor += 1;
            (count, color)
        } else {
            (1, value)
        };
        if count == 0 || raw_indices.len() + count > needed {
            return Err("invalid PCX RLE run length".into());
        }
        raw_indices.resize(raw_indices.len() + count, color);
    }
    let mut indices = Vec::with_capacity(pixel_count);
    for y in 0..height {
        indices.extend_from_slice(&raw_indices[y * bytes_per_line..y * bytes_per_line + width]);
    }
    Ok(DecodedPcx {
        width: width as u16,
        height: height as u16,
        indices,
        palette,
    })
}

pub(in crate::client) fn decode_pcx(
    bytes: &[u8],
    transparent_indices: &[u8],
) -> AssetResult<Image> {
    let pcx = decode_pcx_indexed(bytes)?;
    let mut rgba = Vec::with_capacity(pcx.indices.len() * 4);
    for &index in &pcx.indices {
        let [red, green, blue] = pcx.palette[usize::from(index)];
        let alpha =
            if transparent_indices.contains(&index) || (red > 200 && green < 40 && blue > 200) {
                0 // Civ III PCX magenta color key.
            } else {
                255
            };
        rgba.extend_from_slice(&[red, green, blue, alpha]);
    }
    Ok(Image {
        width: pcx.width,
        height: pcx.height,
        bytes: rgba,
    })
}

/// Whether a palette entry of Civ III's unit art holds the team colour.
pub(in crate::client) fn is_team_entry(index: u8) -> bool {
    index < 16 || (index < 64 && index.is_multiple_of(2))
}

/// A picture with its team entries taken from `team`.
pub(super) fn team_colored(picture: &DecodedPcx, team: &UnitTeamPalette) -> Image {
    let mut bytes = Vec::with_capacity(picture.indices.len() * 4);
    for &index in &picture.indices {
        let palette = if is_team_entry(index) {
            team
        } else {
            &picture.palette
        };
        let [red, green, blue] = palette[usize::from(index)];
        let clear = DEFAULT_PCX_TRANSPARENT_INDICES.contains(&index);
        bytes.extend_from_slice(&[red, green, blue, if clear { 0 } else { 255 }]);
    }
    Image {
        width: picture.width,
        height: picture.height,
        bytes,
    }
}

pub(super) fn decode_pcx_palette(bytes: &[u8]) -> Result<UnitTeamPalette, String> {
    if bytes.len() < 897 || bytes[bytes.len() - 769] != 0x0c {
        return Err("PCX is missing its 256-color palette".into());
    }
    let mut palette = [[0u8; 3]; 256];
    for (index, color) in palette.iter_mut().enumerate() {
        let offset = bytes.len() - 768 + index * 3;
        color.copy_from_slice(&bytes[offset..offset + 3]);
    }
    Ok(palette)
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_PCX_TRANSPARENT_INDICES, DecodedPcx, decode_pcx, team_colored};

    #[test]
    fn decodes_indexed_pcx_palette_and_scanline_padding() {
        let mut bytes = vec![0u8; 128];
        bytes[0] = 0x0a;
        bytes[2] = 1;
        bytes[3] = 8;
        bytes[8..10].copy_from_slice(&2u16.to_le_bytes()); // xmax: three pixels
        bytes[10..12].copy_from_slice(&0u16.to_le_bytes());
        bytes[65] = 1;
        bytes[66..68].copy_from_slice(&4u16.to_le_bytes()); // one padded scanline
        bytes.extend_from_slice(&[1, 2, 0xc1, 3, 4]);
        bytes.push(0x0c);
        let mut palette = vec![0u8; 768];
        palette[3..6].copy_from_slice(&[10, 20, 30]);
        palette[6..9].copy_from_slice(&[40, 50, 60]);
        palette[9..12].copy_from_slice(&[255, 0, 255]);
        bytes.extend_from_slice(&palette);

        let image = decode_pcx(&bytes, &DEFAULT_PCX_TRANSPARENT_INDICES).unwrap();
        assert_eq!((image.width, image.height), (3, 1));
        assert_eq!(
            image.get_image_data(),
            &[[10, 20, 30, 255], [40, 50, 60, 255], [255, 0, 255, 0]]
        );
    }

    #[test]
    fn pcx_transparency_can_use_palette_indices_with_nonmagenta_colors() {
        let mut bytes = vec![0u8; 128];
        bytes[0] = 0x0a;
        bytes[2] = 1;
        bytes[3] = 8;
        bytes[8..10].copy_from_slice(&0u16.to_le_bytes());
        bytes[10..12].copy_from_slice(&0u16.to_le_bytes());
        bytes[65] = 1;
        bytes[66..68].copy_from_slice(&1u16.to_le_bytes());
        bytes.push(1);
        bytes.push(0x0c);
        let mut palette = vec![0u8; 768];
        palette[3..6].copy_from_slice(&[0, 255, 0]);
        bytes.extend_from_slice(&palette);

        let image = decode_pcx(&bytes, &[1]).unwrap();
        assert_eq!(image.get_image_data(), &[[0, 255, 0, 0]]);
    }

    #[test]
    fn rejects_non_indexed_pcx() {
        let mut bytes = vec![0u8; 897];
        bytes[0] = 0x0a;
        assert!(
            decode_pcx(&bytes, &DEFAULT_PCX_TRANSPARENT_INDICES)
                .unwrap_err()
                .to_string()
                .contains("8-bit, single-plane")
        );
    }

    #[test]
    fn only_the_team_ramp_of_a_picture_takes_the_team_colour() {
        let palette = [[10, 20, 30]; 256];
        let picture = DecodedPcx {
            width: 5,
            height: 1,
            indices: vec![0, 15, 16, 17, 255],
            palette,
        };
        let image = team_colored(&picture, &[[1, 2, 3]; 256]);
        let pixels: Vec<_> = image.bytes.chunks(4).collect();
        assert_eq!(pixels[0], [1, 2, 3, 255]);
        assert_eq!(pixels[1], [1, 2, 3, 255]);
        assert_eq!(pixels[2], [1, 2, 3, 255]);
        assert_eq!(pixels[3], [10, 20, 30, 255]);
        assert_eq!(pixels[4][3], 0);
    }
}
