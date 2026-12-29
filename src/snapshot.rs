//! The /v1 map feed sends one complete JSON snapshot per tick. Everything is
//! indexed by stable character ID. A missing character has left the world.
//! Empty slots are explicit nulls, preserving inventory order and capacity.
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "app", derive(bevy::prelude::Resource))]
pub struct Snapshot {
    pub tick: u64,
    pub characters: Vec<Character>,
    #[serde(default)]
    pub crops: Vec<Crop>,
}

impl Snapshot {
    pub fn character(&self, id: u64) -> Option<&Character> {
        // Engine IDs index a dense array. Replays can contain sparse IDs.
        self.characters
            .get(id as usize)
            .filter(|c| c.id == id)
            .or_else(|| self.characters.iter().find(|c| c.id == id))
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct Character {
    pub id: u64,
    pub player: u64,
    pub party: u64,
    pub position: [f32; 2],
    pub hp: i16,
    pub dead: bool,
    pub skills: Vec<Stat>,
    pub inventory: Vec<Option<Stack>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Stat {
    pub name: String,
    pub level: u8,
    pub xp: u32,
    #[serde(default)]
    pub ready_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Stack {
    pub id: u16,
    pub name: String,
    pub amount: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Crop {
    pub position: [u16; 2],
    pub player: Option<u64>,
    pub name: String,
    pub stage: u8,
    pub stages: u8,
}
