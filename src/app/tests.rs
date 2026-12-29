use super::*;
use crate::{
    art::Art,
    hud::{Action, HudTarget},
    scene::Actor,
};
use bevy::{
    asset::RenderAssetUsages,
    camera::RenderTarget,
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
        mouse::MouseButtonInput,
    },
    render::{
        RenderPlugin,
        render_resource::{PollType, TextureFormat},
        renderer::RenderDevice,
        view::screenshot::{Screenshot, save_to_disk},
    },
    window::ExitCondition,
    winit::WinitPlugin,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// Exercise the same camera, tilemap and HUD as the windowed app on an offscreen
/// render target. Set NANITE_TEST_SERVER to check the real socket instead.
#[test]
#[ignore = "requires a graphics adapter or software Vulkan"]
fn render_map_and_character_sheet() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .set(ImagePlugin::default_nearest())
            .disable::<WinitPlugin>(),
    );
    let live = std::env::var("NANITE_TEST_SERVER").ok();
    if let Some(address) = &live {
        app.insert_non_send(Connection::new(ServerInfo {
            url: address.clone(),
            token: None,
        }));
        app.insert_resource(MapConfiguration::new(10, true, None, false));
        register(&mut app);
    } else {
        example(&mut app).unwrap();
    }
    app.finish();
    app.cleanup();
    let compact = std::env::var_os("NANITE_TEST_COMPACT").is_some();
    let (width, height) = if compact { (800, 600) } else { (1280, 800) };
    let window = app
        .world_mut()
        .spawn(Window {
            resolution: (width, height).into(),
            ..default()
        })
        .id();
    let mut target = Image::new_target_texture(width, height, TextureFormat::Rgba8UnormSrgb, None);
    target.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let handle = app.world_mut().resource_mut::<Assets<Image>>().add(target);
    let target: RenderTarget = handle.clone().into();
    app.world_mut().spawn((scene::camera(), target));
    let file = if compact {
        "hud-compact.png"
    } else if live.is_some() {
        "hud-live.png"
    } else {
        "hud-demo.png"
    };
    let path = PathBuf::from("target").join(file);
    if path.exists() {
        std::fs::remove_file(&path).unwrap();
    }
    let started = Instant::now();
    let mut frames = 0;
    loop {
        app.update();
        app.world()
            .resource::<RenderDevice>()
            .wgpu_device()
            .poll(PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .unwrap();
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "Timed out with status {:?}",
            app.world().resource::<Status>()
        );
        if app.world().resource::<View>().selected.is_none()
            || !app.world().contains_resource::<Art>()
        {
            assert_ne!(*app.world().resource::<Status>(), Status::InvalidMap);
            continue;
        }
        frames += 1;
        if frames == 4 {
            // Exercise the same pointer hit tests as a real window.
            let first = if live.is_some() { 5 } else { 0 };
            click(&mut app, window, Action::Select(first));
            assert_eq!(app.world().resource::<View>().selected, Some(first));
            let target = app.world().resource::<Snapshot>().character(first).unwrap();
            let slot = target
                .inventory
                .iter()
                .position(Option::is_some)
                .expect("an occupied slot");
            click(&mut app, window, Action::Slot(slot));
            assert_eq!(
                app.world().resource::<View>().selected,
                Some(first),
                "clicked through the panel"
            );
            let world = app.world_mut();
            assert!(
                world
                    .query::<(&Text, &hud::Readout)>()
                    .iter(world)
                    .any(|(t, kind)| matches!(kind, hud::Readout::Detail) && t.0.contains('×'))
            );
        }
        if frames == 6 {
            let world = app.world_mut();
            let (camera, transform) = world
                .query_filtered::<(&Camera, &GlobalTransform), With<scene::MapCamera>>()
                .single(world)
                .unwrap();
            let snapshot = world.resource::<Snapshot>();
            let (point, name, stage) = world
                .resource::<View>()
                .visible_crops(snapshot)
                .filter(|crop| live.is_none() || (crop.name == "Wheat" && crop.stage == 3))
                .filter_map(|crop| {
                    let tile = Vec2::from(crop.position.map(f32::from)) + Vec2::splat(0.5);
                    let p = camera
                        .world_to_viewport(transform, (tile * crate::tilemap::TILE).extend(30.))
                        .ok()?;
                    Some((
                        p.xy(),
                        crop.name.clone(),
                        format!("{} / {}", crop.stage, crop.stages),
                    ))
                })
                .find(|(p, _, _)| {
                    p.x > 100. && p.x < width as f32 * 0.7 && p.y > 90. && p.y < height as f32 - 60.
                })
                .expect("a visible field");
            world
                .get_mut::<Window>(window)
                .unwrap()
                .set_cursor_position(Some(point));
            app.update();
            let world = app.world_mut();
            let (tip, node) = world
                .query_filtered::<(&Text, &Node), With<hud::CropTip>>()
                .single(world)
                .unwrap();
            assert_eq!(node.display, Display::Flex);
            assert!(tip.0.contains(&name) && tip.0.contains(&stage));
        }
        if frames == 8 {
            app.world_mut()
                .spawn(Screenshot::image(handle.clone()))
                .observe(save_to_disk(path.clone()));
        }
        if frames >= 12 && path.exists() {
            break;
        }
    }
    let world = app.world_mut();
    let selected = world.resource::<View>().selected.unwrap();
    let snapshot = world.resource::<Snapshot>();
    let selected = snapshot.character(selected).unwrap();
    let slots = selected.inventory.len();
    assert!(!selected.dead);
    assert_eq!(selected.skills.len(), 11);
    assert_eq!(slots, 12);
    if live.is_some() {
        let farming = selected
            .skills
            .iter()
            .find(|skill| skill.name == "Farming")
            .unwrap();
        assert!(farming.ready_at > snapshot.tick);
        let countdown = format!("{} ticks", farming.ready_at - snapshot.tick);
        assert!(
            world
                .query::<&Text>()
                .iter(world)
                .any(|text| text.0 == countdown)
        );
    }
    assert!(world.query::<&Actor>().iter(world).count() > 0);
    assert_eq!(
        world
            .query::<&HudTarget>()
            .iter(world)
            .filter(|target| matches!(target.0, Action::Slot(_)))
            .count(),
        slots
    );
    assert!(world.query::<&Text>().iter(world).any(|t| t.0 == "Farming"));
    let image = image::open(&path).unwrap().into_rgb8();
    let panel_pixels = image
        .enumerate_pixels()
        .filter(|(x, y, p)| *x > 960 && *y < 670 && p[0] < 60 && p[1] < 75 && p[2] < 78)
        .count();
    if !compact {
        assert!(panel_pixels > 80_000, "No panel in rendered image");
    }
    assert!(image.pixels().any(|p| p[1] > 120 && p[1] > p[0]));
    assert!(
        image
            .pixels()
            .any(|p| p[0] > 235 && p[1] > 200 && p[2] < 125)
    );

    // Verify closing, tile selection, the follow toggle, and the roster.
    click(&mut app, window, Action::Close);
    assert_eq!(app.world().resource::<View>().selected, None);
    // Drag over the world, outside the panels. Tab should stay within
    // the resulting selection until it is cleared.
    for (cursor, state) in [
        (Vec2::new(105., 95.), Some(ButtonState::Pressed)),
        (Vec2::new(width as f32 - 30., height as f32 - 75.), None),
        (
            Vec2::new(width as f32 - 30., height as f32 - 75.),
            Some(ButtonState::Released),
        ),
    ] {
        let world = app.world_mut();
        world
            .get_mut::<Window>(window)
            .unwrap()
            .set_cursor_position(Some(cursor));
        if let Some(state) = state {
            world.write_message(MouseButtonInput {
                window,
                button: MouseButton::Left,
                state,
            });
        }
        app.update();
        if state.is_none() {
            let world = app.world_mut();
            assert!(world.query::<&hud::Marquee>().single(world).is_ok());
        }
    }
    let group = app.world().resource::<View>().group.clone();
    assert!(group.len() >= 2);
    assert_eq!(app.world().resource::<View>().selected, Some(group[0]));
    key(&mut app, window, KeyCode::Tab, Key::Tab);
    assert_eq!(app.world().resource::<View>().selected, Some(group[1]));
    key(&mut app, window, KeyCode::Escape, Key::Escape);
    assert!(app.world().resource::<View>().group.is_empty());
    let world = app.world_mut();
    let mut actors = world.query_filtered::<&Transform, With<Actor>>();
    let (camera, camera_pos) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<scene::MapCamera>>()
        .single(world)
        .unwrap();
    let point = actors
        .iter(world)
        .filter_map(|t| camera.world_to_viewport(camera_pos, t.translation).ok())
        .map(|point| point.xy())
        .find(|point| {
            point.x > 100.
                && point.x < width as f32 - 20.
                && point.y > 90.
                && point.y < height as f32 - 60.
        })
        .unwrap();
    press(&mut app, window, point);
    assert!(app.world().resource::<View>().selected.is_some());
    assert!(!app.world().resource::<View>().following);
    click(&mut app, window, Action::Follow);
    assert!(app.world().resource::<View>().following);
    click(&mut app, window, Action::Select(1));
    assert_eq!(app.world().resource::<View>().selected, Some(1));
    key(&mut app, window, KeyCode::Tab, Key::Tab);
    assert_eq!(app.world().resource::<View>().selected, Some(2));
    key(&mut app, window, KeyCode::KeyW, Key::Character("w".into()));
    assert!(!app.world().resource::<View>().following);
    assert_eq!(app.world().resource::<View>().selected, Some(2));
    key(&mut app, window, KeyCode::KeyF, Key::Character("f".into()));
    assert!(app.world().resource::<View>().following);
    key(&mut app, window, KeyCode::Escape, Key::Escape);
    assert!(app.world().resource::<View>().selected.is_none());
    click(&mut app, window, Action::Select(0));
    if live.is_none() {
        // A later publication can change capacity, stack size or life state
        // without changing selection. Exercise the largest inventory as well.
        let mut snapshot = app.world_mut().resource_mut::<Snapshot>();
        let c = &mut snapshot.characters[0];
        c.inventory.resize(16, None);
        c.inventory[15] = Some(crate::snapshot::Stack {
            name: "Wheat".into(),
            id: 29,
            amount: u32::MAX,
        });
        app.update();
        click(&mut app, window, Action::Slot(15));
        let world = app.world_mut();
        assert!(
            world
                .query::<&Text>()
                .iter(world)
                .any(|t| t.0.contains("4,294,967,295"))
        );
        let mut snapshot = world.resource_mut::<Snapshot>();
        let c = &mut snapshot.characters[0];
        c.dead = true;
        c.hp = 0;
        c.inventory.fill(None);
        app.update();
        let world = app.world_mut();
        assert_eq!(world.resource::<View>().selected, Some(0));
        assert!(world.query::<&Text>().iter(world).any(|t| t.0 == "Dead"));
        assert!(
            world
                .query::<&Text>()
                .iter(world)
                .any(|t| t.0 == "0 / 16 SLOTS")
        );
        assert_eq!(world.query::<&Actor>().iter(world).count(), 5);
    }
    let world = app.world_mut();
    for (node, tf) in world
        .query_filtered::<(&ComputedNode, &UiGlobalTransform), With<hud::Root>>()
        .iter(world)
    {
        let center = tf.to_scale_angle_translation().2;
        assert!(
            (center + node.size() * 0.5)
                .cmple(Vec2::new(width as f32, height as f32))
                .all(),
            "panel offscreen"
        );
    }
}

fn key(app: &mut App, window: Entity, key_code: KeyCode, logical_key: Key) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            window,
            key_code,
            logical_key: logical_key.clone(),
            text: None,
            repeat: false,
            state,
        });
        app.update();
    }
}

fn click(app: &mut App, window: Entity, action: Action) {
    let world = app.world_mut();
    let point = world
        .query::<(&HudTarget, &UiGlobalTransform)>()
        .iter(world)
        .find(|(target, _)| target.0 == action)
        .unwrap()
        .1
        .to_scale_angle_translation()
        .2;
    press(app, window, point);
}

fn press(app: &mut App, window: Entity, point: Vec2) {
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .set_cursor_position(Some(point));
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window,
        });
        app.update();
    }
}
