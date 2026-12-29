//! Reuse the game's Aseprite animations and 16px item sheets for both views.
use crate::{MapAssets, snapshot::Crop};
use anyhow::{Context, Result, ensure};
use aseprite_loader::loader::AsepriteFile;
use bevy::{
    asset::RenderAssetUsages,
    prelude::{Assets, Handle, Image, ImageNode, Rect, Resource, Sprite, UVec2, Vec2, default},
};
use std::collections::HashMap;

pub fn png(bytes: &[u8]) -> Result<Image> {
    Ok(Image::from_dynamic(
        image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?,
        true,
        RenderAssetUsages::default(),
    ))
}

#[derive(Resource)]
pub struct Art {
    pub items: Handle<Image>,
    pub ui: Handle<Image>,
    pub crops: Handle<Image>,
    pub tools: Handle<Image>,
    clips: HashMap<String, Clip>,
}

struct Clip {
    frames: Vec<(u32, Handle<Image>)>,
    duration: u32,
}

impl Art {
    pub fn load(assets: &MapAssets, images: &mut Assets<Image>) -> Result<Self> {
        let mut load = |path: &str| -> Result<_> {
            let data = assets
                .get(path)
                .with_context(|| format!("Missing {path}"))?;
            Ok(images.add(png(data)?))
        };
        let items = load("sprites/Cute_Fantasy/Icons/No Outline/items.png")?;
        let tools = load("sprites/Cute_Fantasy/Icons/No Outline/Tool_Icons_NO_Outline.png")?;
        let ui = load("sprites/Cute_Fantasy_UI/UI_Icons.png")?;
        let crops = load("sprites/Cute_Fantasy/Crops/Crops.png")?;
        let file = AsepriteFile::load(
            assets
                .get("player.aseprite")
                .context("Missing player art")?,
        )
        .map_err(|err| anyhow::anyhow!("Invalid player art: {err:?}"))?;
        let (width, height) = file.size();
        let mut clips = HashMap::new();
        for tag in &file.tags {
            if !matches!(
                tag.name.split_once('_'),
                Some(("walk" | "idle" | "mine" | "fish", _))
            ) {
                continue;
            }
            let mut frames = vec![];
            let mut duration = 0;
            for index in tag.range.clone().map(usize::from) {
                let frame = file.frames.get(index).context("Bad animation frame")?;
                let mut pixels = image::RgbaImage::new(width.into(), height.into());
                file.combined_frame_image(index, &mut pixels)
                    .map_err(|err| anyhow::anyhow!("Bad animation: {err:?}"))?;
                duration += u32::from(frame.duration.max(1));
                let image = Image::from_dynamic(pixels.into(), true, RenderAssetUsages::default());
                frames.push((duration, images.add(image)));
            }
            if duration > 0 {
                clips
                    .entry(tag.name.clone())
                    .or_insert(Clip { frames, duration });
            }
        }
        ensure!(clips.contains_key("idle_s"), "Missing idle_s animation");
        Ok(Self {
            items,
            ui,
            crops,
            tools,
            clips,
        })
    }

    pub fn frame(&self, tag: &str, millis: u32) -> Handle<Image> {
        let clip = self.clips.get(tag).unwrap_or(&self.clips["idle_s"]);
        let elapsed = millis % clip.duration;
        let index = clip.frames.partition_point(|(end, _)| *end <= elapsed);
        clip.frames[index].1.clone()
    }

    pub fn icon(&self, name: &str) -> Option<ImageNode> {
        let (sheet, col, row) = if let Some(row) = crop_row(name.trim_end_matches("Seed")) {
            (&self.crops, if name.ends_with("Seed") { 1 } else { 6 }, row)
        } else {
            match name {
                "WateringCanFull" | "WateringCanEmtpy" | "WateringCanEmpty" => (&self.tools, 6, 0),
                "Hoe" => (&self.tools, 5, 0),
                "StoneAxe" | "BronzeAxe" | "IronAxe" => (&self.tools, 1, 0),
                "StonePickaxe" | "BronzePickaxe" | "IronPickaxe" => (&self.tools, 2, 0),
                "BronzeSword" | "IronSword" => (&self.tools, 4, 0),
                "FishingRod" => (&self.tools, 7, 0),
                "Hammer" => (&self.tools, 8, 0),
                "BasicWood" => (&self.items, 8, 4),
                "RockOre" => (&self.items, 8, 0),
                "TinOre" => (&self.items, 9, 0),
                "IronOre" => (&self.items, 9, 1),
                "CopperOre" => (&self.items, 12, 1),
                "IronIngot" => (&self.items, 10, 0),
                "BronzeIngot" => (&self.items, 10, 1),
                "RawShrimp" => (&self.items, 0, 2),
                "RawTrout" => (&self.items, 2, 2),
                "CookedShrimp" => (&self.items, 5, 2),
                "CookedTrout" => (&self.items, 6, 2),
                _ => return None,
            }
        };
        let mut image = icon(sheet, col, row);
        if name == "WateringCanFull" {
            image.color = bevy::prelude::Color::srgb(0.43, 0.88, 1.);
        }
        Some(image)
    }

    pub fn plant(&self, crop: &Crop) -> Option<Sprite> {
        let row = crop_row(&crop.name)?;
        // The first column is a planting marker. Four distinct sprites follow
        // the seed packet, ending with the mature plant.
        let phases = u32::from(crop.stages.max(1));
        let phase = (u32::from(crop.stage) * 4 / phases).clamp(1, 4);
        let mut rect = tile(if crop.stage == 0 { 0 } else { 1 + phase }, row);
        // Most mature plants are two tiles tall.
        if crop.stage > 0 && row > 0 {
            rect.min.y -= 16.;
        }
        Some(Sprite {
            image: self.crops.clone(),
            rect: Some(rect),
            ..default()
        })
    }
}

fn crop_row(name: &str) -> Option<u32> {
    Some(match name {
        "Wheat" => 0,
        "Tomato" => 2,
        "Carrot" => 4,
        "Corn" => 8,
        "Pumpkin" => 10,
        "Cabbage" => 14,
        "Cucumber" => 16,
        "Melon" => 18,
        "Strawberry" => 20,
        "Squash" => 22,
        "Sunflower" => 28,
        "Potato" => 32,
        _ => return None,
    })
}

pub fn tile(col: u32, row: u32) -> Rect {
    let at = UVec2::new(col, row).as_vec2() * 16.;
    Rect::from_corners(at, at + Vec2::splat(16.))
}

pub fn icon(sheet: &Handle<Image>, col: u32, row: u32) -> ImageNode {
    ImageNode {
        rect: Some(tile(col, row)),
        ..ImageNode::new(sheet.clone())
    }
}
