use serde::{Deserialize, Serialize};
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use strum::EnumString;

pub mod snapshot;

#[cfg(feature = "app")]
pub mod app;
#[cfg(feature = "app")]
mod art;
#[cfg(feature = "app")]
mod hud;
#[cfg(feature = "app")]
mod remote;
#[cfg(feature = "app")]
mod scene;
#[cfg(feature = "app")]
mod tilemap;
#[cfg(all(feature = "app", target_arch = "wasm32"))]
mod wasm_api;

#[derive(
    Debug, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize, Copy, Clone, Serialize, Deserialize,
)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[cfg(feature = "app")]
    pub fn extend(&self, z: f32) -> bevy::prelude::Vec3 {
        bevy::prelude::Vec3::new(self.x, self.y, z)
    }
}

#[derive(
    Debug, Clone, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
pub struct ServerInfo {
    pub url: String,
    pub token: Option<String>,
}

pub type MapAssets = HashMap<String, Vec<u8>>;

#[derive(
    Debug, Clone, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[cfg_attr(feature = "app", derive(bevy::ecs::resource::Resource))]
pub struct MapConfiguration {
    pub tickrate: u64,
    pub controls_enabled: bool,
    pub camera_position: Vec2,
    /// The id of the character entity to follow
    pub follow_id: Option<u64>,
    pub loop_timeline: bool,
}

impl MapConfiguration {
    pub fn new(
        tickrate: u64,
        controls_enabled: bool,
        follow_id: Option<u64>,
        loop_timeline: bool,
    ) -> MapConfiguration {
        MapConfiguration {
            tickrate,
            controls_enabled,
            camera_position: Vec2::new(0., 0.),
            follow_id,
            loop_timeline,
        }
    }
}

/// Events to control how the map behaves
#[derive(
    Debug, Clone, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
pub enum MapEvent {
    TimelineFrame(TimelineFrame),
    ClearTimeline,
    UpdateConfiguration(MapConfiguration),
    UpdateServerInfo(ServerInfo),
    UpdateAssets(MapAssets),
    ConnectionClosed,
}

#[derive(
    Debug, Default, Clone, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "app", derive(bevy::ecs::resource::Resource))]
pub struct TimelineFrame {
    // List of ids of characters that moved and their new positions
    pub character_movements: HashMap<u64, Vec2>,
    // List of actions that characters performed on the tick before they moved
    pub character_actions: HashMap<u64, (Action, Vec2)>,
    // List of NPC movements performed on the tick
    pub npc_movements: HashMap<u64, Vec2>,
    // List of actions that NPCs performed on the tick
    pub npc_actions: HashMap<u64, (Action, Vec2)>,
}

#[derive(
    Debug,
    Clone,
    Serialize,
    Deserialize,
    EnumString,
    strum::Display,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[strum(serialize_all = "lowercase")]
pub enum Action {
    #[serde(rename = "fishing")]
    Fishing,
    #[serde(rename = "mining")]
    Mining,
}

impl Action {
    pub fn to_string_with_direction(&self, player: Vec2, target: Vec2) -> String {
        let x = target.x - player.x;
        let y = target.y - player.y;
        let vertical = if y > 0. {
            "n"
        } else if y < 0. {
            "s"
        } else {
            ""
        };
        let horizontal = if x > 0. {
            "e"
        } else if x < 0. {
            "w"
        } else {
            ""
        };
        if vertical.is_empty() && horizontal.is_empty() {
            self.to_string()
        } else {
            format!("{self}_{vertical}{horizontal}")
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_assets_recursively(path: &Path, assets: &mut MapAssets) -> std::io::Result<()> {
    fn visit(root: &Path, path: &Path, assets: &mut MapAssets) -> std::io::Result<()> {
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() && entry.file_name() != "backups" {
                visit(root, &path, assets)?;
            } else if kind.is_file()
                && matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("ldtk" | "ldtkl" | "png" | "aseprite")
                )
            {
                let name = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/");
                assets.insert(name, std::fs::read(path)?);
            }
        }
        Ok(())
    }
    visit(path, path, assets)
}
