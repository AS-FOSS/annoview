//! Image extensions and next/previous stepping inside one ordered list.

use std::path::{Path, PathBuf};

/// Extensions of the folder list. Each one needs a loader in `flake.nix` and a sample in `tests/formats/`.
pub const EXTENSIONS: [&str; 14] =
    ["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "avif", "heic", "heif", "jxl", "svg", "ico"];

pub fn is_image(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// The file `step` places after `cur` (negative is before), wrapping at the ends.
/// None when the folder holds no other image.
pub fn neighbor(list: &[PathBuf], cur: &Path, step: i64) -> Option<PathBuf> {
    let others = list.iter().filter(|p| p.as_path() != cur).count();
    if others == 0 {
        return None;
    }
    let n = list.len() as i64;
    let next = match list.iter().position(|p| p == cur) {
        Some(i) => (i as i64 + step).rem_euclid(n),
        None if step > 0 => 0,
        None => n - 1,
    };
    Some(list[next as usize].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(v: &[&str]) -> Vec<PathBuf> {
        v.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn neighbors_wrap() {
        let l = paths(&["/d/a.png", "/d/b.png", "/d/c.png"]);
        assert_eq!(neighbor(&l, Path::new("/d/a.png"), 1), Some(PathBuf::from("/d/b.png")));
        assert_eq!(neighbor(&l, Path::new("/d/c.png"), 1), Some(PathBuf::from("/d/a.png")));
        assert_eq!(neighbor(&l, Path::new("/d/a.png"), -1), Some(PathBuf::from("/d/c.png")));
    }

    #[test]
    fn lone_image_has_no_neighbor() {
        let l = paths(&["/d/a.png"]);
        assert_eq!(neighbor(&l, Path::new("/d/a.png"), 1), None);
        assert_eq!(neighbor(&[], Path::new("/d/a.png"), 1), None);
    }

    #[test]
    fn unlisted_current_starts_at_an_end() {
        let l = paths(&["/d/a.png", "/d/b.png"]);
        assert_eq!(neighbor(&l, Path::new("/d/z.txt"), 1), Some(PathBuf::from("/d/a.png")));
        assert_eq!(neighbor(&l, Path::new("/d/z.txt"), -1), Some(PathBuf::from("/d/b.png")));
    }

    #[test]
    fn extension_filter() {
        assert!(is_image(Path::new("/d/a.PNG")));
        assert!(is_image(Path::new("/d/a.webp")));
        assert!(!is_image(Path::new("/d/a.txt")));
        assert!(!is_image(Path::new("/d/png")));
    }

    const CLAIMED: [(&str, &str); 14] = [
        ("png", "image/png"),
        ("jpg", "image/jpeg"),
        ("jpeg", "image/jpeg"),
        ("webp", "image/webp"),
        ("gif", "image/gif"),
        ("bmp", "image/bmp"),
        ("tif", "image/tiff"),
        ("tiff", "image/tiff"),
        ("avif", "image/avif"),
        ("heic", "image/heic"),
        ("heif", "image/heif"),
        ("jxl", "image/jxl"),
        ("svg", "image/svg+xml"),
        ("ico", "image/vnd.microsoft.icon"),
    ];

    #[test]
    fn folder_list_and_desktop_file_claim_the_same_formats() {
        let mut ext: Vec<&str> = CLAIMED.iter().map(|c| c.0).collect();
        let mut listed = EXTENSIONS.to_vec();
        ext.sort_unstable();
        listed.sort_unstable();
        assert_eq!(listed, ext);
        let desktop = include_str!("../../data/io.github.sadigaxund.Annoview.desktop");
        let line = desktop.lines().find_map(|l| l.strip_prefix("MimeType=")).expect("MimeType line");
        let mut claimed: Vec<&str> = line.split(';').filter(|m| !m.is_empty()).collect();
        let mut want: Vec<&str> = CLAIMED.iter().map(|c| c.1).collect();
        claimed.sort_unstable();
        want.sort_unstable();
        want.dedup();
        assert_eq!(claimed, want);
    }

    #[test]
    fn every_claimed_format_has_a_sample() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/formats");
        for e in EXTENSIONS {
            assert!(dir.join(format!("sample.{e}")).is_file(), "no sample for {e}");
        }
    }
}
