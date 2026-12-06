//! Asynchronous in-game 75×100 mob portrait loader with local-first lookup:
//! 1. Live image bytes captured directly from DarkSwords.exe memory (`TargetPanel`)
//! 2. Local DarkSwords Godot client cache (`%APPDATA%\Godot\app_userdata\DarkSwords\client\cache\images\avatars\`)
//! 3. Tracker's own disk cache (`mob_avatars/{avatar_id}.img` or `mob_avatars/by_name/{slug}.img`)
//! 4. Fallback download from `flow.darkswords.net/darkswords/avatars/{avatar_id}.jpg` (cached locally)

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::bestiary::normalize_mob_key;
use crate::web_market;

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
    req_tx: Sender<AvatarKey>,
    res_rx: Receiver<(AvatarKey, Option<ColorImage>)>,
    by_name_dir: PathBuf,
}

fn client_avatar_cache_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let godot_avatars = PathBuf::from(&appdata)
            .join("Godot")
            .join("app_userdata")
            .join("DarkSwords")
            .join("client")
            .join("cache")
            .join("images")
            .join("avatars");
        if godot_avatars.is_dir() {
            dirs.push(godot_avatars);
        }
    }
    dirs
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

fn load_or_fetch_bytes(
    local_dirs: &[PathBuf],
    cache_dir: &Path,
    by_name_dir: &Path,
    key: &AvatarKey,
) -> Option<Vec<u8>> {
    match key {
        AvatarKey::Id(avatar_id) => {
            if let Some(b) = read_from_local_client(local_dirs, *avatar_id) {
                return Some(b);
            }
            let cached = cache_dir.join(format!("{avatar_id}.img"));
            if let Ok(b) = fs::read(&cached) {
                if !b.is_empty() {
                    return Some(b);
                }
            }
            if let Ok(b) = web_market::fetch_avatar_image(*avatar_id) {
                let _ = fs::write(&cached, &b);
                return Some(b);
            }
            None
        }
        AvatarKey::Name(slug) => {
            let cached = by_name_dir.join(format!("{slug}.img"));
            if let Ok(b) = fs::read(&cached) {
                if !b.is_empty() {
                    return Some(b);
                }
            }
            None
        }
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
    pub fn new() -> Self {
        let cache_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("mob_avatars")))
            .unwrap_or_else(|| PathBuf::from("mob_avatars"));
        let by_name_dir = cache_dir.join("by_name");
        let _ = fs::create_dir_all(&by_name_dir);
        let local_dirs = client_avatar_cache_dirs();

        let (req_tx, req_rx) = mpsc::channel::<AvatarKey>();
        let (res_tx, res_rx) = mpsc::channel::<(AvatarKey, Option<ColorImage>)>();
        let worker_by_name = by_name_dir.clone();

        std::thread::spawn(move || {
            while let Ok(key) = req_rx.recv() {
                let img = load_or_fetch_bytes(&local_dirs, &cache_dir, &worker_by_name, &key)
                    .and_then(|b| decode_portrait(&b));
                if res_tx.send((key, img)).is_err() {
                    break;
                }
            }
        });

        Self {
            entries: HashMap::new(),
            req_tx,
            res_rx,
            by_name_dir,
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
                    self.entries.insert(key, AvatarEntry::Missing);
                }
            }
        }
        if loaded_any {
            ctx.request_repaint();
        }
    }

    /// Decode & register raw portrait bytes captured directly from DarkSwords.exe memory,
    /// persisting to `mob_avatars/by_name/{slug}.img` for offline reuse.
    pub fn register_live_bytes(
        &mut self,
        ctx: &egui::Context,
        mob_name: &str,
        bytes: &[u8],
    ) -> Option<egui::TextureId> {
        let slug = slugify(mob_name);
        if slug.is_empty() {
            return None;
        }
        let key = AvatarKey::Name(slug.clone());
        if let Some(AvatarEntry::Ready(h)) = self.entries.get(&key) {
            return Some(h.id());
        }
        if let Some(img) = decode_portrait(bytes) {
            let cached = self.by_name_dir.join(format!("{slug}.img"));
            if !cached.exists() {
                let _ = fs::write(&cached, bytes);
            }
            let handle = ctx.load_texture(
                format!("mob_avatar_name_{slug}"),
                img,
                TextureOptions::LINEAR,
            );
            let id = handle.id();
            self.entries.insert(key, AvatarEntry::Ready(handle));
            return Some(id);
        }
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
