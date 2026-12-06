//! Asynchronous in-game item sprite loader with local-first lookup:
//! 1. Local DarkSwords client cache (`%APPDATA%\Godot\app_userdata\DarkSwords\client\cache\images\items\`)
//! 2. Tracker's own disk cache (`item_icons/` next to the executable)
//! 3. Fallback download from `flow.darkswords.net/darkswords/items/{item_id}.gif` (saved to disk cache)

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::web_market;

enum IconEntry {
    Loading,
    Ready(TextureHandle),
    Missing,
}

pub struct ItemIconCache {
    entries: HashMap<i32, IconEntry>,
    req_tx: Sender<i32>,
    res_rx: Receiver<(i32, Option<ColorImage>)>,
}

fn client_item_cache_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let godot_items = PathBuf::from(&appdata)
            .join("Godot")
            .join("app_userdata")
            .join("DarkSwords")
            .join("client")
            .join("cache")
            .join("images")
            .join("items");
        if godot_items.is_dir() {
            dirs.push(godot_items);
        }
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

fn load_or_fetch_bytes(
    local_dirs: &[PathBuf],
    cache_dir: &Path,
    item_id: i32,
) -> Option<Vec<u8>> {
    // 1. Local DarkSwords client cache on this machine
    if let Some(b) = read_from_local_client(local_dirs, item_id) {
        return Some(b);
    }
    // 2. Tracker's own local disk cache
    let cached = cache_dir.join(format!("{item_id}.img"));
    if let Ok(b) = fs::read(&cached) {
        if !b.is_empty() {
            return Some(b);
        }
    }
    // 3. Fallback: download once and cache locally
    if let Ok(b) = web_market::fetch_item_gif(item_id) {
        let _ = fs::write(&cached, &b);
        return Some(b);
    }
    None
}

impl ItemIconCache {
    pub fn new() -> Self {
        let cache_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("item_icons")))
            .unwrap_or_else(|| PathBuf::from("item_icons"));
        let _ = fs::create_dir_all(&cache_dir);
        let local_dirs = client_item_cache_dirs();

        let (req_tx, req_rx) = mpsc::channel::<i32>();
        let (res_tx, res_rx) = mpsc::channel::<(i32, Option<ColorImage>)>();

        std::thread::spawn(move || {
            while let Ok(item_id) = req_rx.recv() {
                let img = load_or_fetch_bytes(&local_dirs, &cache_dir, item_id)
                    .and_then(|b| decode_image(&b));
                if res_tx.send((item_id, img)).is_err() {
                    break;
                }
            }
        });

        Self {
            entries: HashMap::new(),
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
                    self.entries.insert(item_id, IconEntry::Missing);
                }
            }
        }
        if loaded_any {
            ctx.request_repaint();
        }
    }

    /// Fast-path O(1) lookup for an already-uploaded GPU texture (no allocation, no network).
    pub fn get_ready(&self, item_id: i32) -> Option<egui::TextureId> {
        if item_id <= 0 {
            return None;
        }
        match self.entries.get(&item_id) {
            Some(IconEntry::Ready(handle)) => Some(handle.id()),
            _ => None,
        }
    }

    /// Decode & register raw image bytes read directly from DarkSwords.exe memory (zero network).
    pub fn register_bytes(
        &mut self,
        ctx: &egui::Context,
        item_id: i32,
        bytes: &[u8],
    ) -> Option<egui::TextureId> {
        if let Some(IconEntry::Ready(h)) = self.entries.get(&item_id) {
            return Some(h.id());
        }
        if let Some(img) = decode_image(bytes) {
            let handle = ctx.load_texture(
                format!("item_icon_{item_id}"),
                img,
                TextureOptions::LINEAR,
            );
            let id = handle.id();
            self.entries.insert(item_id, IconEntry::Ready(handle));
            return Some(id);
        }
        None
    }

    /// Get the texture for `item_id` if ready, or queue a background load on first request.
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
