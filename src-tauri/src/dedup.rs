use crate::db::Database;
use gphotos_core::DuplicateMatch;
use img_hash::{HasherConfig, ImageHash};
use std::path::PathBuf;

/// Computes an 8x8 perceptual hash (hex string) for a local image file.
pub fn compute_image_phash(path: &std::path::Path) -> Result<String, String> {
    let img = img_hash::image::open(path)
        .map_err(|e| format!("Failed to open image {}: {e}", path.display()))?;
    let hasher = HasherConfig::new().to_hasher();
    let hash = hasher.hash_image(&img);
    Ok(hash.to_base64())
}

/// Computes Hamming distance between two base64-encoded perceptual hashes.
pub fn phash_distance(a: &str, b: &str) -> Option<u32> {
    let ha = ImageHash::<[u8; 8]>::from_base64(a).ok()?;
    let hb = ImageHash::<[u8; 8]>::from_base64(b).ok()?;
    Some(ha.dist(&hb))
}

/// Compares local image files against the indexed Google Photos library pHashes
/// to warn about past-date duplicates or visually similar shots before uploading.
pub fn find_local_duplicates(
    db: &Database,
    local_paths: Vec<PathBuf>,
    max_distance: u32,
) -> Result<Vec<DuplicateMatch>, String> {
    let indexed = db.get_all_phashes().map_err(|e| e.to_string())?;
    let mut matches = Vec::new();

    for path in local_paths {
        let local_hash = match compute_image_phash(&path) {
            Ok(h) => h,
            Err(_) => continue,
        };

        for (item_id, filename, taken_at, remote_hash) in &indexed {
            if let Some(dist) = phash_distance(&local_hash, remote_hash) {
                if dist <= max_distance {
                    matches.push(DuplicateMatch {
                        local_path: path.display().to_string(),
                        matched_item_id: item_id.clone(),
                        matched_filename: filename.clone(),
                        hamming_distance: dist,
                        taken_at: taken_at.clone(),
                    });
                    break;
                }
            }
        }
    }

    Ok(matches)
}

#[cfg(test)]
mod tests {
    use super::*;
    use img_hash::image::{DynamicImage, Rgba, RgbaImage};

    #[test]
    fn identical_images_have_zero_hamming_distance() {
        let tmp = std::env::temp_dir().join("mirage_phash_test.png");
        let mut img = RgbaImage::new(32, 32);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = Rgba([(x * 7) as u8, (y * 7) as u8, 128, 255]);
        }
        DynamicImage::ImageRgba8(img).save(&tmp).unwrap();

        let h1 = compute_image_phash(&tmp).unwrap();
        let h2 = compute_image_phash(&tmp).unwrap();
        assert_eq!(phash_distance(&h1, &h2), Some(0));
        let _ = std::fs::remove_file(&tmp);
    }
}
