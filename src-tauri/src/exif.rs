use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use filetime::FileTime;
use little_exif::exif_tag::ExifTag;
use little_exif::metadata::Metadata;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// Checks whether a JPEG/TIFF/PNG already contains an internal EXIF DateTimeOriginal tag
/// using `kamadak-exif`.
pub fn has_exif_date_original(path: &Path) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut reader = BufReader::new(file);
    let Ok(exif_data) = exif::Reader::new().read_from_container(&mut reader) else {
        return false;
    };
    exif_data
        .get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)
        .is_some()
}

/// Parses an ISO-8601 or `YYYY-MM-DD HH:MM:SS` date string into `NaiveDateTime`.
pub fn parse_taken_at(taken_at: &str) -> Option<NaiveDateTime> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(taken_at) {
        return Some(dt.naive_utc());
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d",
        "%Y:%m:%d %H:%M:%S",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(taken_at, fmt) {
            return Some(dt);
        }
        if fmt == "%Y-%m-%d" {
            if let Ok(d) = chrono::NaiveDate::parse_from_str(taken_at, fmt) {
                return d.and_hms_opt(12, 0, 0);
            }
        }
    }
    None
}

/// Repairs missing EXIF DateTimeOriginal / CreateDate headers for JPEG/PNG files
/// and updates the OS file modified timestamp (`filetime`).
/// Returns `Ok(true)` if EXIF metadata was injected, `Ok(false)` if only mtime was updated.
pub fn repair_media_metadata(path: &Path, taken_at: &str) -> Result<bool, String> {
    let naive_dt = parse_taken_at(taken_at)
        .ok_or_else(|| format!("Unrecognized taken_at date format: {taken_at}"))?;

    let mut exif_written = false;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "tif" | "tiff")
        && !has_exif_date_original(path)
    {
        let exif_str = naive_dt.format("%Y:%m:%d %H:%M:%S").to_string();
        let mut metadata = Metadata::new_from_path(path).unwrap_or_else(|_| Metadata::new());
        metadata.set_tag(ExifTag::DateTimeOriginal(exif_str.clone()));
        metadata.set_tag(ExifTag::CreateDate(exif_str));
        if metadata.write_to_file(path).is_ok() {
            exif_written = true;
        }
    }

    let utc_dt = Utc.from_utc_datetime(&naive_dt);
    let ft = FileTime::from_unix_time(utc_dt.timestamp(), 0);
    filetime::set_file_mtime(path, ft)
        .map_err(|e| format!("Failed to set file mtime on {}: {e}", path.display()))?;

    Ok(exif_written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use img_hash::image::{DynamicImage, Rgb, RgbImage};

    #[test]
    fn injects_missing_exif_and_sets_mtime_on_jpeg() {
        let tmp = std::env::temp_dir().join("mirage_exif_test.jpg");
        let mut img = RgbImage::new(16, 16);
        for px in img.pixels_mut() {
            *px = Rgb([100, 150, 200]);
        }
        DynamicImage::ImageRgb8(img).save(&tmp).unwrap();

        assert!(!has_exif_date_original(&tmp));
        let repaired = repair_media_metadata(&tmp, "2024-08-15T14:22:10").unwrap();
        assert!(repaired);
        assert!(has_exif_date_original(&tmp));

        let _ = std::fs::remove_file(&tmp);
    }
}
