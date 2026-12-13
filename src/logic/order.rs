//! Next and previous image order that matches GNOME Files, without any GIO types.
//! Rules follow `nautilus_file_compare_for_sort` in Nautilus src/nautilus-file.c (50.4).

use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Type,
    Modified,
    Accessed,
    Created,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    pub key: SortKey,
    pub reversed: bool,
}

pub const NAME_ASC: Spec = Spec { key: SortKey::Name, reversed: false };

/// One image with the values the sort keys need. Collation keys come from GLib.
/// A size of -1 and a time of 0 mean unknown.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub name: String,
    pub display: String,
    pub display_key: Vec<u8>,
    pub size: i64,
    pub mtime: i64,
    pub atime: i64,
    pub btime: i64,
    pub type_key: Option<Vec<u8>>,
    pub mime_key: Vec<u8>,
}

/// Reads a sort name from folder metadata (`date_modified`) or from the
/// `default-sort-order` setting (`mtime`). Unsupported names give None.
pub fn key_from_name(s: &str) -> Option<SortKey> {
    Some(match s {
        "name" => SortKey::Name,
        "size" => SortKey::Size,
        "type" => SortKey::Type,
        "date_modified" | "mtime" => SortKey::Modified,
        "date_accessed" | "atime" => SortKey::Accessed,
        "date_created" | "btime" => SortKey::Created,
        _ => return None,
    })
}

/// Folder metadata wins over the default, as in `get_directory_sort_by` in nautilus-files-view.c.
/// An unsupported sort name (starred, recency, trashed_on, unknown) gives name order, ascending.
pub fn spec_from(meta_sort: Option<&str>, meta_reversed: Option<&str>, default: Spec) -> Spec {
    let reversed = match meta_reversed {
        Some("true") => true,
        Some("false") => false,
        _ => default.reversed,
    };
    match meta_sort {
        Some(s) => key_from_name(s).map_or(NAME_ASC, |key| Spec { key, reversed }),
        None => Spec { key: default.key, reversed },
    }
}

/// Files puts names that start with `.` or `#` after all others (SORT_LAST_CHAR in nautilus-file.c).
fn sorts_last(display: &str) -> bool {
    display.starts_with('.') || display.starts_with('#')
}

fn by_display(a: &Entry, b: &Entry) -> Ordering {
    match (sorts_last(&a.display), sorts_last(&b.display)) {
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ => a.display_key.cmp(&b.display_key),
    }
}

/// Last tie breaker in Files: display name, then raw name.
fn by_full_path(a: &Entry, b: &Entry) -> Ordering {
    by_display(a, b).then_with(|| a.name.cmp(&b.name))
}

/// Unknown values come first, then known ones in ascending order.
fn by_known(a: Option<i64>, b: Option<i64>) -> Ordering {
    a.cmp(&b)
}

fn by_type(a: &Entry, b: &Entry) -> Ordering {
    if a.mime_key == b.mime_key {
        return Ordering::Equal;
    }
    match (&a.type_key, &b.type_key) {
        (Some(x), Some(y)) => x.cmp(y).then_with(|| a.mime_key.cmp(&b.mime_key)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn known(v: i64, unknown: i64) -> Option<i64> {
    (v != unknown).then_some(v)
}

/// Compares two entries as Files does. Reversing flips the whole result, ties included.
pub fn compare(a: &Entry, b: &Entry, spec: Spec) -> Ordering {
    let ord = match spec.key {
        SortKey::Name => by_full_path(a, b),
        SortKey::Size => by_known(known(a.size, -1), known(b.size, -1)).then_with(|| by_full_path(a, b)),
        SortKey::Type => by_type(a, b).then_with(|| by_full_path(a, b)),
        SortKey::Modified => by_known(known(a.mtime, 0), known(b.mtime, 0)).then_with(|| by_full_path(a, b)),
        SortKey::Accessed => by_known(known(a.atime, 0), known(b.atime, 0)).then_with(|| by_full_path(a, b)),
        SortKey::Created => by_known(known(a.btime, 0), known(b.btime, 0)).then_with(|| by_full_path(a, b)),
    };
    if spec.reversed {
        ord.reverse()
    } else {
        ord
    }
}

pub fn sort(v: &mut [Entry], spec: Spec) {
    v.sort_by(|a, b| compare(a, b, spec));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test keys are the lowercase name, which stands in for a GLib collation key.
    fn e(name: &str) -> Entry {
        Entry {
            name: name.into(),
            display: name.into(),
            display_key: name.to_lowercase().into_bytes(),
            size: 100,
            mtime: 1000,
            atime: 1000,
            btime: 1000,
            type_key: Some(b"png image".to_vec()),
            mime_key: b"image/png".to_vec(),
        }
    }

    fn names(v: &[Entry]) -> Vec<&str> {
        v.iter().map(|x| x.name.as_str()).collect()
    }

    fn sorted(mut v: Vec<Entry>, key: SortKey, reversed: bool) -> Vec<Entry> {
        sort(&mut v, Spec { key, reversed });
        v
    }

    #[test]
    fn name_orders_by_key_then_raw_name() {
        let v = sorted(vec![e("b.png"), e("B.png"), e("a.png")], SortKey::Name, false);
        assert_eq!(names(&v), ["a.png", "B.png", "b.png"]);
    }

    #[test]
    fn dot_and_hash_names_go_last() {
        let v = sorted(vec![e(".a.png"), e("z.png"), e("#b.png"), e("m.png")], SortKey::Name, false);
        assert_eq!(names(&v), ["m.png", "z.png", "#b.png", ".a.png"]);
        let r = sorted(vec![e(".a.png"), e("z.png"), e("m.png")], SortKey::Name, true);
        assert_eq!(names(&r), [".a.png", "z.png", "m.png"]);
    }

    #[test]
    fn size_ascending_is_smallest_first_unknown_before_known() {
        let mut a = e("a.png");
        a.size = 300;
        let mut b = e("b.png");
        b.size = 100;
        let mut c = e("c.png");
        c.size = -1;
        let v = sorted(vec![a.clone(), b.clone(), c.clone()], SortKey::Size, false);
        assert_eq!(names(&v), ["c.png", "b.png", "a.png"]);
        let v = sorted(vec![a, b, c], SortKey::Size, true);
        assert_eq!(names(&v), ["a.png", "b.png", "c.png"]);
    }

    #[test]
    fn time_ascending_is_oldest_first() {
        for (key, set) in [
            (SortKey::Modified, (|x: &mut Entry, t| x.mtime = t) as fn(&mut Entry, i64)),
            (SortKey::Accessed, |x, t| x.atime = t),
            (SortKey::Created, |x, t| x.btime = t),
        ] {
            let (mut a, mut b, mut c) = (e("a.png"), e("b.png"), e("c.png"));
            set(&mut a, 30);
            set(&mut b, 10);
            set(&mut c, 20);
            let v = sorted(vec![a.clone(), b.clone(), c.clone()], key, false);
            assert_eq!(names(&v), ["b.png", "c.png", "a.png"], "{key:?}");
            let v = sorted(vec![a, b, c], key, true);
            assert_eq!(names(&v), ["a.png", "c.png", "b.png"], "{key:?}");
        }
    }

    #[test]
    fn ties_use_name_and_reverse_flips_them_too() {
        let v = sorted(vec![e("c.png"), e("a.png"), e("b.png")], SortKey::Modified, false);
        assert_eq!(names(&v), ["a.png", "b.png", "c.png"]);
        let v = sorted(vec![e("c.png"), e("a.png"), e("b.png")], SortKey::Modified, true);
        assert_eq!(names(&v), ["c.png", "b.png", "a.png"]);
    }

    #[test]
    fn type_orders_by_description_then_mime() {
        let mut j = e("a.jpg");
        j.type_key = Some(b"jpeg image".to_vec());
        j.mime_key = b"image/jpeg".to_vec();
        let mut w = e("b.webp");
        w.type_key = Some(b"webp image".to_vec());
        w.mime_key = b"image/webp".to_vec();
        let p = e("c.png");
        let v = sorted(vec![p.clone(), w.clone(), j.clone()], SortKey::Type, false);
        assert_eq!(names(&v), ["a.jpg", "c.png", "b.webp"]);
        let v = sorted(vec![p, w, j], SortKey::Type, true);
        assert_eq!(names(&v), ["b.webp", "c.png", "a.jpg"]);
    }

    #[test]
    fn same_mime_type_falls_through_to_name() {
        let v = sorted(vec![e("b.png"), e("a.png")], SortKey::Type, false);
        assert_eq!(names(&v), ["a.png", "b.png"]);
    }

    #[test]
    fn metadata_names_map_to_keys() {
        for (s, k) in [
            ("name", SortKey::Name),
            ("size", SortKey::Size),
            ("type", SortKey::Type),
            ("date_modified", SortKey::Modified),
            ("date_accessed", SortKey::Accessed),
            ("date_created", SortKey::Created),
            ("mtime", SortKey::Modified),
            ("atime", SortKey::Accessed),
            ("btime", SortKey::Created),
        ] {
            assert_eq!(key_from_name(s), Some(k), "{s}");
        }
        for s in ["starred", "recency", "trashed_on", "bogus", ""] {
            assert_eq!(key_from_name(s), None, "{s}");
        }
    }

    #[test]
    fn spec_prefers_metadata_over_default() {
        let d = Spec { key: SortKey::Size, reversed: true };
        assert_eq!(spec_from(Some("date_modified"), Some("false"), d), Spec { key: SortKey::Modified, reversed: false });
        assert_eq!(spec_from(Some("date_modified"), None, d), Spec { key: SortKey::Modified, reversed: true });
        assert_eq!(spec_from(None, Some("false"), d), Spec { key: SortKey::Size, reversed: false });
        assert_eq!(spec_from(None, None, d), d);
        assert_eq!(spec_from(Some("name"), Some("true"), NAME_ASC), Spec { key: SortKey::Name, reversed: true });
    }

    #[test]
    fn unsupported_or_bad_values_give_name_ascending() {
        let d = Spec { key: SortKey::Size, reversed: true };
        assert_eq!(spec_from(Some("starred"), Some("true"), d), NAME_ASC);
        assert_eq!(spec_from(Some("trashed_on"), None, d), NAME_ASC);
        assert_eq!(spec_from(Some("recency"), None, NAME_ASC), NAME_ASC);
        assert_eq!(spec_from(None, Some("maybe"), NAME_ASC), NAME_ASC);
    }
}
