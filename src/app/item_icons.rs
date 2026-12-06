//! Asynchronous in-game item sprite loader with strictly local PC lookup (no web downloads):
//! 1. Local classic DarkSwords client cache (`%PUBLIC%\Documents\Data\*\items\`)
//! 2. Local Godot DarkSwords client cache (`%APPDATA%\Godot\app_userdata\DarkSwords\client\cache\images\items\`)
//! 3. Tracker's own SQLite BLOB cache (`item_icons` table in `ds_tracker.db`)
//! Plus live `DarkSwords.exe` memory capture (`register_bytes`) with automatic refresh when the
//! game swaps a temporary placeholder (grey sack) for the real sprite.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::db::TrackerDb;

enum IconEntry {
    Loading,
    Ready(TextureHandle),
    Missing,
}

pub struct ItemIconCache {
    entries: HashMap<i32, IconEntry>,
    /// Tracks the latest `reader` memory-image version registered per `item_id`
    /// so we automatically replace temporary grey-sack placeholders once the game
    /// finishes loading the real sprite into `TdsInventoryItem`.
    mem_versions: HashMap<i32, u64>,
    req_tx: Sender<i32>,
    res_rx: Receiver<(i32, Option<ColorImage>)>,
}

fn push_unique_dir(dirs: &mut Vec<PathBuf>, dir: PathBuf) {
    if dir.is_dir() && !dirs.iter().any(|d| d == &dir) {
        dirs.push(dir);
    }
}

pub(crate) fn discover_local_cache_dirs(subdir: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    // 1. Classic Delphi DarkSwords client cache: %PUBLIC%\Documents\Data\<server_hash>\<subdir>
    let public_root = std::env::var("PUBLIC")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(r"C:\Users\Public"));
    let data_root = public_root.join("Documents").join("Data");
    if let Ok(entries) = fs::read_dir(&data_root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                push_unique_dir(&mut dirs, p.join(subdir));
            }
        }
    }

    // 2. Godot DarkSwords client cache: %APPDATA%\Godot\app_userdata\DarkSwords\client\cache\images\<subdir>
    if let Ok(appdata) = std::env::var("APPDATA") {
        let godot_dir = PathBuf::from(&appdata)
            .join("Godot")
            .join("app_userdata")
            .join("DarkSwords")
            .join("client")
            .join("cache")
            .join("images")
            .join(subdir);
        push_unique_dir(&mut dirs, godot_dir);
    }

    dirs
}

fn read_from_local_client(dirs: &[PathBuf], item_id: i32) -> Option<Vec<u8>> {
    for dir in dirs {
        for ext in ["gif", "jpg", "jpeg", "png", "webp"] {
            let p = dir.join(format!("{item_id}.{ext}"));
            if let Ok(b) = fs::read(&p) {
                if !b.is_empty() {
                    return Some(b);
                }
            }
        }
    }
    None
}

fn load_local_bytes(local_dirs: &[PathBuf], db: &TrackerDb, item_id: i32) -> Option<Vec<u8>> {
    // 1. Local DarkSwords client cache on this PC
    if let Some(b) = read_from_local_client(local_dirs, item_id) {
        return Some(b);
    }
    // 2. Tracker's own SQLite BLOB cache
    if let Some(b) = db.get_item_icon(item_id) {
        return Some(b);
    }
    None
}

impl ItemIconCache {
    pub fn new(db: TrackerDb) -> Self {
        let local_dirs = discover_local_cache_dirs("items");

        let (req_tx, req_rx) = mpsc::channel::<i32>();
        let (res_tx, res_rx) = mpsc::channel::<(i32, Option<ColorImage>)>();

        std::thread::spawn(move || {
            while let Ok(item_id) = req_rx.recv() {
                let img = load_local_bytes(&local_dirs, &db, item_id)
                    .and_then(|b| decode_image(&b));
                if res_tx.send((item_id, img)).is_err() {
                    break;
                }
            }
        });

        Self {
            entries: HashMap::new(),
            mem_versions: HashMap::new(),
            req_tx,
            res_rx,
        }
    }

    /// Drain decoded images from the background thread and upload them as GPU textures.
    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut loaded_any = false;
        while let Ok((item_id, img_opt)) = self.res_rx.try_recv() {
            match img_opt {
                Some(img) => {
                    let handle = ctx.load_texture(
                        format!("item_icon_{item_id}"),
                        img,
                        TextureOptions::LINEAR,
                    );
                    self.entries.insert(item_id, IconEntry::Ready(handle));
                    loaded_any = true;
                }
                None => {
                    // Only mark Missing if a live memory texture wasn't registered in the meantime
                    if !matches!(self.entries.get(&item_id), Some(IconEntry::Ready(_))) {
                        self.entries.insert(item_id, IconEntry::Missing);
                    }
                }
            }
        }
        if loaded_any {
            ctx.request_repaint();
        }
    }

    /// Fast-path O(1) lookup for an already-uploaded GPU texture (no allocation, no disk I/O).
    pub fn get_ready(&self, item_id: i32) -> Option<egui::TextureId> {
        if item_id <= 0 {
            return None;
        }
        match self.entries.get(&item_id) {
            Some(IconEntry::Ready(handle)) => Some(handle.id()),
            _ => None,
        }
    }

    /// Last memory-image version registered via `register_bytes` for `item_id` (0 if none).
    pub fn mem_version(&self, item_id: i32) -> u64 {
        self.mem_versions.get(&item_id).copied().unwrap_or(0)
    }

    /// Decode & register raw image bytes read directly from DarkSwords.exe memory (zero network).
    /// Replaces an existing texture if `version` is newer (e.g. grey sack -> real sprite).
    pub fn register_bytes(
        &mut self,
        ctx: &egui::Context,
        item_id: i32,
        version: u64,
        bytes: &[u8],
    ) -> Option<egui::TextureId> {
        let prev_ver = self.mem_version(item_id);
        if prev_ver >= version {
            if let Some(IconEntry::Ready(h)) = self.entries.get(&item_id) {
                return Some(h.id());
            }
        }
        if let Some(img) = decode_image(bytes) {
            let handle = ctx.load_texture(
                format!("item_icon_{item_id}_v{version}"),
                img,
                TextureOptions::LINEAR,
            );
            let id = handle.id();
            self.entries.insert(item_id, IconEntry::Ready(handle));
            self.mem_versions.insert(item_id, version);
            return Some(id);
        }
        None
    }

    /// Get the texture for `item_id` if ready, or queue a background local-cache load.
    pub fn get_or_request(&mut self, item_id: i32) -> Option<egui::TextureId> {
        if item_id <= 0 {
            return None;
        }
        match self.entries.get(&item_id) {
            Some(IconEntry::Ready(handle)) => Some(handle.id()),
            Some(IconEntry::Loading | IconEntry::Missing) => None,
            None => {
                self.entries.insert(item_id, IconEntry::Loading);
                let _ = self.req_tx.send(item_id);
                None
            }
        }
    }
}

fn decode_image(bytes: &[u8]) -> Option<ColorImage> {
    let dyn_img = image::load_from_memory(bytes).ok()?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 || w > 512 || h > 512 {
        return None;
    }
    Some(ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        rgba.as_raw(),
    ))
}
