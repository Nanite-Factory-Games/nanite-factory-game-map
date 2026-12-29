//! Draw each populated 32 x 32 block with one mesh per tileset and layer.
//! Coordinates follow the engine's LDtk import, including the shared edge
//! between levels. No entities, transforms or picking observers per ground tile.
use crate::MapAssets;
use anyhow::{Context, Result, ensure};
use bevy::{
    asset::RenderAssetUsages,
    mesh::Indices,
    prelude::{
        Assets, ColorMaterial, Commands, Component, IVec2, Image, Mesh, Mesh2d, MeshMaterial2d,
        Rect, Transform, UVec2, Vec2, default,
    },
    render::render_resource::PrimitiveTopology,
};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

pub const TILE: f32 = 16.;
const BLOCK: i32 = 32 * TILE as i32;

#[derive(Deserialize)]
struct Project {
    defs: Definitions,
    levels: Vec<Level>,
}

#[derive(Deserialize)]
struct Definitions {
    tilesets: Vec<Tileset>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tileset {
    uid: u32,
    rel_path: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Level {
    identifier: String,
    world_x: i32,
    world_y: i32,
    px_wid: i32,
    px_hei: i32,
    external_rel_path: Option<String>,
    layer_instances: Option<Vec<Layer>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Layer {
    #[serde(rename = "__tilesetDefUid")]
    tileset: Option<u32>,
    #[serde(rename = "__gridSize")]
    grid: u16,
    visible: bool,
    grid_tiles: Vec<Tile>,
    auto_layer_tiles: Vec<Tile>,
    entity_instances: Vec<Object>,
}

#[derive(Deserialize)]
struct Tile {
    px: [i32; 2],
    src: [u32; 2],
    f: u8,
}

#[derive(Deserialize)]
struct Object {
    #[serde(rename = "__grid")]
    grid: [i32; 2],
    #[serde(rename = "__tile")]
    tile: Option<ObjectTile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ObjectTile {
    tileset_uid: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

#[derive(Default)]
struct Block {
    positions: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Block {
    fn quad(&mut self, at: Vec2, size: Vec2, source: Vec2, sheet: Vec2, flip: u8) {
        let first = self.positions.len() as u32;
        let [x, y] = at.to_array();
        let [x1, y1] = (at + size).to_array();
        self.positions
            .extend([[x, y, 0.], [x1, y, 0.], [x1, y1, 0.], [x, y1, 0.]]);
        let [mut u, mut v] = (source / sheet).to_array();
        let [mut u1, mut v1] = ((source + size) / sheet).to_array();
        if flip & 1 != 0 {
            std::mem::swap(&mut u, &mut u1);
        }
        if flip & 2 != 0 {
            std::mem::swap(&mut v, &mut v1);
        }
        self.uv.extend([[u, v1], [u1, v1], [u1, v], [u, v]]);
        self.indices.extend([0, 1, 2, 0, 2, 3].map(|n| first + n));
    }

    fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

fn relative(path: &str) -> String {
    let mut parts = vec!["map"];
    for part in path.split('/') {
        match part {
            ".." => {
                parts.pop();
            }
            "" | "." => (),
            name => parts.push(name),
        }
    }
    parts.join("/")
}

pub struct Terrain {
    sheets: HashMap<u32, Image>,
    blocks: BTreeMap<(i32, u32, i32, i32), Block>,
    pub bounds: Rect,
}

impl Terrain {
    pub fn decode(assets: &MapAssets) -> Result<Self> {
        let project: Project =
            serde_json::from_slice(assets.get("map/map.ldtk").context("Missing map/map.ldtk")?)?;
        let mut map = Self {
            sheets: default(),
            blocks: default(),
            bounds: Rect::EMPTY,
        };
        for sheet in project.defs.tilesets {
            if let Some(path) = sheet.rel_path
                && let Some(bytes) = assets.get(&relative(&path))
            {
                map.sheets.insert(sheet.uid, crate::art::png(bytes)?);
            }
        }
        for mut level in project.levels {
            if level.identifier == "RecipePalette" {
                continue;
            }
            if let Some(path) = level.external_rel_path.as_ref() {
                let data = assets
                    .get(&relative(path))
                    .with_context(|| format!("Missing level {path}"))?;
                level = serde_json::from_slice(data)?;
            }
            map.add_level(level)?;
        }
        ensure!(!map.blocks.is_empty(), "No visible LDtk tiles found");
        Ok(map)
    }

    fn add_level(&mut self, level: Level) -> Result<()> {
        let width = level.px_wid;
        let height = level.px_hei;
        ensure!(width > 0 && height > 0, "Empty map level");
        let offset = IVec2::new(
            (level.world_x / width) * (width - TILE as i32),
            ((-level.world_y / height) - 1).max(0) * (height - TILE as i32),
        );
        self.bounds = self.bounds.union(Rect::from_corners(
            offset.as_vec2(),
            offset.as_vec2() + Vec2::new(width as f32, height as f32),
        ));
        for (z, layer) in level
            .layer_instances
            .context("No level layers")?
            .into_iter()
            .rev()
            .enumerate()
        {
            if !layer.visible {
                continue;
            }
            let grid = i32::from(layer.grid);
            let mut quad = |uid, local: IVec2, size: Vec2, src, flip| -> Result<()> {
                let sheet = self
                    .sheets
                    .get(&uid)
                    .with_context(|| format!("Missing tileset {uid}"))?;
                let at = offset + IVec2::new(local.x, height - local.y - grid);
                self.blocks
                    .entry((z as i32, uid, at.x / BLOCK, at.y / BLOCK))
                    .or_default()
                    .quad(at.as_vec2(), size, src, sheet.size_f32(), flip);
                Ok(())
            };
            if let Some(uid) = layer.tileset {
                for tile in layer.grid_tiles.into_iter().chain(layer.auto_layer_tiles) {
                    quad(
                        uid,
                        tile.px.into(),
                        Vec2::splat(grid as f32),
                        UVec2::from(tile.src).as_vec2(),
                        tile.f,
                    )?;
                }
            }
            for object in layer.entity_instances {
                if let Some(tile) = object.tile {
                    quad(
                        tile.tileset_uid,
                        IVec2::from(object.grid) * grid,
                        Vec2::new(tile.w as f32, tile.h as f32),
                        Vec2::new(tile.x as f32, tile.y as f32),
                        0,
                    )?;
                }
            }
        }
        Ok(())
    }

    pub fn spawn(
        self,
        commands: &mut Commands,
        images: &mut Assets<Image>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<ColorMaterial>,
    ) {
        let sheets: HashMap<_, _> = self
            .sheets
            .into_iter()
            .map(|(uid, image)| (uid, materials.add(ColorMaterial::from(images.add(image)))))
            .collect();
        for ((z, uid, _, _), block) in self.blocks {
            commands.spawn((
                MapBlock,
                Mesh2d(meshes.add(block.mesh())),
                MeshMaterial2d(sheets[&uid].clone()),
                Transform::from_xyz(0., 0., z as f32),
            ));
        }
    }
}

#[derive(Component)]
pub struct MapBlock;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_paths_in_the_transferred_bundle() {
        assert_eq!(relative("../sprites/a.png"), "sprites/a.png");
        assert_eq!(relative("map/X0Y1.ldtkl"), "map/map/X0Y1.ldtkl");
    }

    #[test]
    fn quad_flips_the_texture_without_changing_geometry() {
        let mut block = Block::default();
        block.quad(
            Vec2::ZERO,
            Vec2::splat(16.),
            Vec2::ZERO,
            Vec2::splat(32.),
            3,
        );
        assert_eq!(block.positions[2], [16., 16., 0.]);
        assert_eq!(block.uv[0], [0.5, 0.]);
        assert_eq!(block.uv[2], [0., 0.5]);
    }
}
