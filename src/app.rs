//! Native and browser entry points share the same map, camera and HUD systems.
use crate::{
    MapAssets, MapConfiguration, ServerInfo, hud,
    remote::{self, Connection, PendingAssets, Status, Timeline},
    scene::{self, View},
    snapshot::Snapshot,
};
pub use bevy;
use bevy::prelude::*;

fn window(canvas: Option<String>) -> App {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(ImagePlugin::default_nearest())
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Nanite Factory".into(),
                    resolution: (1280, 800).into(),
                    fit_canvas_to_parent: canvas.is_some(),
                    canvas,
                    ..default()
                }),
                ..default()
            }),
    );
    app.world_mut().spawn(scene::camera());
    app
}

fn register(app: &mut App) {
    app.insert_resource(ClearColor(Color::srgb_u8(16, 29, 34)))
        .init_resource::<View>()
        .init_resource::<Snapshot>()
        .init_resource::<Status>()
        .init_resource::<PendingAssets>()
        .init_resource::<Timeline>()
        .add_systems(Startup, hud::fonts)
        .add_systems(
            PreUpdate,
            (remote::receive, remote::replay, scene::load).chain(),
        )
        .add_systems(
            Update,
            (
                scene::sync,
                scene::animate,
                hud::resize,
                scene::controls,
                scene::highlight,
                scene::crops,
                hud::draw,
                hud::hover,
                hud::crop_tip,
                hud::marquee,
            )
                .chain(),
        );
}

pub fn start_from_server_info(
    url: String,
    token: Option<String>,
    canvas_id: Option<String>,
) -> anyhow::Result<()> {
    let mut app = window(canvas_id);
    app.insert_non_send(Connection::new(ServerInfo { url, token }));
    app.insert_resource(MapConfiguration::new(10, true, None, false));
    register(&mut app);
    app.run();
    Ok(())
}

pub fn start_from_configuration(
    config: MapConfiguration,
    assets: MapAssets,
    canvas_id: Option<String>,
) {
    let mut app = window(canvas_id);
    app.insert_resource(config)
        .insert_resource(PendingAssets(Some(assets)))
        .insert_resource(Status::Replay);
    register(&mut app);
    app.run();
}

#[cfg(not(target_arch = "wasm32"))]
fn example(app: &mut App) -> anyhow::Result<()> {
    let mut assets = MapAssets::new();
    crate::get_assets_recursively(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .as_path(),
        &mut assets,
    )?;
    let frame: Snapshot = serde_json::from_str(include_str!("../example/farm.json"))?;
    let mut config = MapConfiguration::new(10, true, Some(0), false);
    config.camera_position = crate::Vec2::new(10., 225.);
    app.insert_resource(config)
        .insert_resource(PendingAssets(Some(assets)))
        .insert_resource(Status::Demo)
        .insert_resource(frame);
    register(app);
    Ok(())
}

/// Inspect a local example snapshot with the same rendering and input as live mode.
#[cfg(not(target_arch = "wasm32"))]
pub fn demo() -> anyhow::Result<()> {
    let mut app = window(None);
    example(&mut app)?;
    app.run();
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
