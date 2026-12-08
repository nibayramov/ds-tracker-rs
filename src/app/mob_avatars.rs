//! Asynchronous in-game 75×100 mob portrait loader with strictly local PC lookup (no web downloads):
//! 1. Live image bytes captured directly from DarkSwords.exe memory (`TargetPanel`)
//! 2. Local classic DarkSwords client cache (`%PUBLIC%\Documents\Data\*\avatars\`)
//! 3. Local Godot DarkSwords client cache (`%APPDATA%\Godot\app_userdata\DarkSwords\client\cache\images\avatars\`)
//! 4. Tracker's own SQLite BLOB cache (`mob_avatars` table in `ds_tracker.db`)

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use super::item_icons::discover_local_cache_dirs;
use crate::bestiary::normalize_mob_key;
use crate::db::TrackerDb;

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
enum AvatarKey {
    Id(i32),
    Name(String),
}

enum AvatarEntry {
    Loading,
    Ready(TextureHandle),
    Missing,
}

pub struct MobAvatarCache {
    entries: HashMap<AvatarKey, AvatarEntry>,
    live_versions: HashMap<String, u64>,
    req_tx: Sender<AvatarKey>,
    res_rx: Receiver<(AvatarKey, Option<ColorImage>)>,
    db: TrackerDb,
}

fn slugify(name: &str) -> String {
    normalize_mob_key(name)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn read_from_local_client(dirs: &[PathBuf], avatar_id: i32) -> Option<Vec<u8>> {
    for dir in dirs {
        for ext in ["jpg", "jpeg", "png", "gif", "webp"] {
            let p = dir.join(format!("{avatar_id}.{ext}"));
            if let Ok(b) = fs::read(&p) {
                if !b.is_empty() {
                    return Some(b);
                }
            }
        }
    }
    None
}

fn load_local_bytes(
    local_dirs: &[PathBuf],
    db: &TrackerDb,
    key: &AvatarKey,
) -> Option<Vec<u8>> {
    match key {
        AvatarKey::Id(avatar_id) => {
            if let Some(b) = read_from_local_client(local_dirs, *avatar_id) {
                return Some(b);
            }
            let db_key = format!("id:{avatar_id}");
            if let Some(b) = db.get_mob_avatar(&db_key) {
                return Some(b);
            }
            None
        }
        AvatarKey::Name(slug) => db.get_mob_avatar(&format!("name:{slug}")),
    }
}

fn decode_portrait(bytes: &[u8]) -> Option<ColorImage> {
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

impl MobAvatarCache {
    pub fn new(db: TrackerDb) -> Self {
        let local_dirs = discover_local_cache_dirs("avatars");

        let (req_tx, req_rx) = mpsc::channel::<AvatarKey>();
        let (res_tx, res_rx) = mpsc::channel::<(AvatarKey, Option<ColorImage>)>();
        let worker_db = db.clone();

        std::thread::spawn(move || {
            while let Ok(key) = req_rx.recv() {
                let img = load_local_bytes(&local_dirs, &worker_db, &key)
                    .and_then(|b| decode_portrait(&b));
                if res_tx.send((key, img)).is_err() {
                    break;
                }
            }
        });

        Self {
            entries: HashMap::new(),
            live_versions: HashMap::new(),
            req_tx,
            res_rx,
            db,
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut loaded_any = false;
        while let Ok((key, img_opt)) = self.res_rx.try_recv() {
            match img_opt {
                Some(img) => {
                    let tex_name = match &key {
                        AvatarKey::Id(id) => format!("mob_avatar_id_{id}"),
                        AvatarKey::Name(slug) => format!("mob_avatar_name_{slug}"),
                    };
                    let handle = ctx.load_texture(tex_name, img, TextureOptions::LINEAR);
                    self.entries.insert(key, AvatarEntry::Ready(handle));
                    loaded_any = true;
                }
                None => {
                    if !matches!(self.entries.get(&key), Some(AvatarEntry::Ready(_))) {
                        self.entries.insert(key, AvatarEntry::Missing);
                    }
                }
            }
        }
        if loaded_any {
            ctx.request_repaint();
        }
    }

    /// Last live-memory portrait version registered for `mob_name` (0 if none).
    pub fn live_version(&self, mob_name: &str) -> u64 {
        let slug = slugify(mob_name);
        self.live_versions.get(&slug).copied().unwrap_or(0)
    }

    /// Decode & register raw portrait bytes captured directly from DarkSwords.exe memory,
    /// persisting to `mob_avatars` in SQLite for offline reuse. Replaces any earlier
    /// placeholder texture when `version` advances.
    pub fn register_live_bytes(
        &mut self,
        ctx: &egui::Context,
        mob_name: &str,
        version: u64,
        bytes: &[u8],
    ) -> Option<egui::TextureId> {
        let slug = slugify(mob_name);
        if slug.is_empty() {
            return None;
        }
        let key = AvatarKey::Name(slug.clone());
        let prev_ver = self.live_versions.get(&slug).copied().unwrap_or(0);
        if prev_ver >= version {
            if let Some(AvatarEntry::Ready(h)) = self.entries.get(&key) {
                return Some(h.id());
            }
        }
        if let Some(img) = decode_portrait(bytes) {
            if prev_ver > 0 {
                self.db.put_mob_avatar(&format!("name:{slug}"), bytes);
            } else {
                self.db.put_mob_avatar_if_absent(&format!("name:{slug}"), bytes);
            }
            let handle = ctx.load_texture(
                format!("mob_avatar_name_{slug}_v{version}"),
                img,
                TextureOptions::LINEAR,
            );
            let id = handle.id();
            self.entries.insert(key, AvatarEntry::Ready(handle));
            self.live_versions.insert(slug, version);
            return Some(id);
        }
        // Remember the failed version so it is not re-decoded every frame.
        self.live_versions.insert(slug, version);
        None
    }

    /// Get the portrait texture for a mob, preferring `avatar_id` (official CDN / Godot cache)
    /// and falling back to live-captured `by_name` disk/memory portrait.
    pub fn get_or_request(&mut self, mob_name: &str, avatar_id: i32) -> Option<egui::TextureId> {
        if avatar_id > 0 {
            let key = AvatarKey::Id(avatar_id);
            match self.entries.get(&key) {
                Some(AvatarEntry::Ready(h)) => return Some(h.id()),
                Some(AvatarEntry::Loading) => {}
                Some(AvatarEntry::Missing) => {}
                None => {
                    self.entries.insert(key.clone(), AvatarEntry::Loading);
                    let _ = self.req_tx.send(key);
                }
            }
        }

        let slug = slugify(mob_name);
        if !slug.is_empty() {
            let key = AvatarKey::Name(slug);
            match self.entries.get(&key) {
                Some(AvatarEntry::Ready(h)) => return Some(h.id()),
                Some(AvatarEntry::Loading | AvatarEntry::Missing) => {}
                None => {
                    self.entries.insert(key.clone(), AvatarEntry::Loading);
                    let _ = self.req_tx.send(key);
                }
            }
        }
        None
    }
}
