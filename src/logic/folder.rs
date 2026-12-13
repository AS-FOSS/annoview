//! Image extensions and next/previous stepping inside one ordered list.

use std::path::{Path, PathBuf};

pub const EXTENSIONS: [&str; 8] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff"];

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
}
