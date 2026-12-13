//! Lists the images next to a file in the order GNOME Files shows them.
//! Reads GIO folder metadata and the Files default-sort settings on every call.
//! Files 50 reads only the icon-view keys for list and grid views (get_directory_sort_by in
//! nautilus-files-view.c). The list-view keys are listed in nautilus-metadata.c and never read.

use crate::logic::folder::is_image;
use crate::logic::order::{self, Entry, SortKey, Spec, NAME_ASC};
use gtk::gio::prelude::*;
use gtk::{gio, glib};
use std::path::{Path, PathBuf};

const META_SORT: &str = "metadata::nautilus-icon-view-sort-by";
const META_REVERSED: &str = "metadata::nautilus-icon-view-sort-reversed";
const SCHEMA: &str = "org.gnome.nautilus.preferences";
const ATTRS: &str = "standard::name,standard::display-name,standard::type,standard::size,standard::content-type,time::modified,time::access,time::created";

/// Collation key bytes from GLib, the function Files uses for names and types.
fn key(s: &str, filename: bool) -> Vec<u8> {
    unsafe {
        let p = if filename {
            glib::ffi::g_utf8_collate_key_for_filename(s.as_ptr() as *const _, s.len() as isize)
        } else {
            glib::ffi::g_utf8_collate_key(s.as_ptr() as *const _, s.len() as isize)
        };
        let v = std::ffi::CStr::from_ptr(p).to_bytes().to_vec();
        glib::ffi::g_free(p as *mut _);
        v
    }
}

/// The Files default order for folders without metadata. Missing schema or key gives name order.
fn default_spec(dir: &Path) -> Spec {
    if glib::user_special_dir(glib::UserDirectory::Downloads).as_deref() == Some(dir) {
        return Spec { key: SortKey::Modified, reversed: true };
    }
    let Some(schema) = gio::SettingsSchemaSource::default().and_then(|s| s.lookup(SCHEMA, true)) else {
        return NAME_ASC;
    };
    if !schema.has_key("default-sort-order") || !schema.has_key("default-sort-in-reverse-order") {
        return NAME_ASC;
    }
    let s = gio::Settings::new(SCHEMA);
    Spec {
        key: order::key_from_name(&s.string("default-sort-order")).unwrap_or(SortKey::Name),
        reversed: s.boolean("default-sort-in-reverse-order"),
    }
}

/// Order of the folder: folder metadata first, then the Files default. Name order when unreadable.
pub fn folder_spec(dir: &Path) -> Spec {
    let info = gio::File::for_path(dir).query_info(&format!("{META_SORT},{META_REVERSED}"), gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE).ok();
    let get = |a: &str| info.as_ref().and_then(|i| i.attribute_string(a)).map(|s| s.to_string());
    order::spec_from(get(META_SORT).as_deref(), get(META_REVERSED).as_deref(), default_spec(dir))
}

fn entry(info: &gio::FileInfo) -> Entry {
    let name = info.name().to_string_lossy().into_owned();
    let display = info.display_name().to_string();
    let mime = info.content_type().map(|c| c.to_string()).unwrap_or_default();
    let time = |a: &str| i64::try_from(info.attribute_uint64(a)).unwrap_or(0);
    Entry {
        display_key: key(&display, true),
        type_key: (!mime.is_empty()).then(|| key(&gio::content_type_get_description(&mime), false)),
        mime_key: key(&mime, false),
        size: info.size(),
        mtime: time("time::modified"),
        atime: time("time::access"),
        btime: time("time::created"),
        name,
        display,
    }
}

/// Image files of the folder holding `file`, in the order Files shows.
pub fn list_images(file: &Path) -> Vec<PathBuf> {
    let dir = file.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let spec = folder_spec(dir);
    let Ok(rd) = gio::File::for_path(dir).enumerate_children(ATTRS, gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE) else {
        return Vec::new();
    };
    let mut v: Vec<Entry> = rd
        .filter_map(|i| i.ok())
        .filter(|i| i.file_type() == gio::FileType::Regular && is_image(Path::new(&i.name())))
        .map(|i| entry(&i))
        .collect();
    order::sort(&mut v, spec);
    v.into_iter().map(|e| dir.join(e.name)).collect()
}
