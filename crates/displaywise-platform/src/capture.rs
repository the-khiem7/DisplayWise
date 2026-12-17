//! Screenshot file names and PNG encoding. No OS calls.

use std::path::{Path, PathBuf};

/// A calendar date and time of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl Stamp {
    /// Converts seconds since 1970-01-01 (UTC) to a calendar stamp.
    pub fn from_unix(secs: i64) -> Stamp {
        let days = secs.div_euclid(86_400);
        let rest = secs.rem_euclid(86_400) as u32;
        // days since 1970-01-01 to civil date (proleptic Gregorian calendar)
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        Stamp {
            year,
            month,
            day,
            hour: rest / 3600,
            minute: rest % 3600 / 60,
            second: rest % 60,
        }
    }
}

/// File name of a screenshot taken at `stamp`, for example
/// `DisplayWise-2026-12-17_14-05-09.png`.
pub fn file_name(stamp: Stamp) -> String {
    format!(
        "DisplayWise-{:04}-{:02}-{:02}_{:02}-{:02}-{:02}.png",
        stamp.year, stamp.month, stamp.day, stamp.hour, stamp.minute, stamp.second
    )
}

/// A path in `dir` for a screenshot taken at `stamp` that does not exist yet.
/// A second shot in the same second gets `-2`, `-3` and so on.
pub fn unique_path(dir: &Path, stamp: Stamp, exists: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(file_name(stamp));
    if !exists(&first) {
        return first;
    }
    let base = file_name(stamp);
    let stem = base.trim_end_matches(".png");
    (2u32..)
        .map(|n| dir.join(format!("{stem}-{n}.png")))
        .find(|p| !exists(p))
        .expect("an unused name exists")
}

/// The folder screenshots are written to: the configured one when it is not
/// empty, else `DisplayWise` inside the pictures folder.
pub fn screenshot_dir(configured: &str, pictures: Option<PathBuf>) -> Option<PathBuf> {
    let configured = configured.trim();
    if !configured.is_empty() {
        return Some(PathBuf::from(configured));
    }
    pictures.map(|p| p.join("DisplayWise"))
}

/// Encodes a 32 bit image in blue, green, red, unused byte order as an RGB PNG.
pub fn encode_png_bgra(width: u32, height: u32, bgra: &[u8]) -> Result<Vec<u8>, String> {
    let expected = width as usize * height as usize * 4;
    if width == 0 || height == 0 || bgra.len() != expected {
        return Err(format!(
            "image data is {} bytes, expected {expected} for {width}x{height}",
            bgra.len()
        ));
    }
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for px in bgra.as_chunks::<4>().0 {
        rgb.extend_from_slice(&[px[2], px[1], px[0]]);
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgb).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// The eight byte signature every PNG file starts with.
pub const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp() -> Stamp {
        Stamp {
            year: 2026,
            month: 12,
            day: 7,
            hour: 4,
            minute: 5,
            second: 9,
        }
    }

    #[test]
    fn name_is_padded_and_sortable() {
        assert_eq!(file_name(stamp()), "DisplayWise-2026-12-07_04-05-09.png");
    }

    #[test]
    fn unix_time_converts() {
        let s = Stamp::from_unix(0);
        assert_eq!(
            (s.year, s.month, s.day, s.hour, s.minute, s.second),
            (1970, 1, 1, 0, 0, 0)
        );
        // 2024-02-29 23:59:58 UTC (leap day)
        let s = Stamp::from_unix(1_709_251_198);
        assert_eq!(
            (s.year, s.month, s.day, s.hour, s.minute, s.second),
            (2024, 2, 29, 23, 59, 58)
        );
        // 2000-03-01 00:00:00 UTC
        let s = Stamp::from_unix(951_868_800);
        assert_eq!((s.year, s.month, s.day), (2000, 3, 1));
        // before the epoch: 1969-12-31 23:59:59
        let s = Stamp::from_unix(-1);
        assert_eq!(
            (s.year, s.month, s.day, s.hour, s.minute, s.second),
            (1969, 12, 31, 23, 59, 59)
        );
    }

    #[test]
    fn same_second_gets_a_suffix() {
        let dir = Path::new("shots");
        let taken = [
            file_name(stamp()),
            file_name(stamp()).replace(".png", "-2.png"),
        ];
        let path = unique_path(dir, stamp(), |p| {
            taken
                .iter()
                .any(|t| p.file_name().is_some_and(|n| n == t.as_str()))
        });
        assert_eq!(path, dir.join("DisplayWise-2026-12-07_04-05-09-3.png"));
        assert_eq!(
            unique_path(dir, stamp(), |_| false),
            dir.join("DisplayWise-2026-12-07_04-05-09.png")
        );
    }

    #[test]
    fn folder_uses_setting_then_pictures() {
        assert_eq!(
            screenshot_dir(" X:\\shots ", Some(PathBuf::from("pics"))),
            Some(PathBuf::from("X:\\shots"))
        );
        assert_eq!(
            screenshot_dir("", Some(PathBuf::from("pics"))),
            Some(PathBuf::from("pics").join("DisplayWise"))
        );
        assert_eq!(screenshot_dir("  ", None), None);
    }

    #[test]
    fn png_has_signature_and_decodes_with_swapped_channels() {
        // two pixels: blue and red, as blue-green-red-unused bytes
        let bytes = encode_png_bgra(2, 1, &[255, 0, 0, 0, 0, 0, 255, 0]).unwrap();
        assert_eq!(bytes[..8], PNG_SIGNATURE);
        let decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        let mut reader = decoder.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (2, 1));
        assert_eq!(&buf[..6], &[0, 0, 255, 255, 0, 0]);
    }

    #[test]
    fn png_rejects_wrong_sizes() {
        assert!(encode_png_bgra(0, 1, &[]).is_err());
        assert!(encode_png_bgra(2, 2, &[0; 8]).is_err());
    }
}
