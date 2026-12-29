//! World rendering and camera controls. The snapshot owns identity and stats,
//! while the sprites interpolate between published positions.
use crate::{
    MapConfiguration,
    art::Art,
    hud::{self, Action, HudTarget},
    remote::{PendingAssets, Status, Timeline},
    snapshot::{Crop, Snapshot},
    tilemap::{MapBlock, TILE, Terrain},
};
use bevy::{
    ecs::system::SystemParam,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
};
use std::collections::HashSet;

/// Logical pixels per second, independent of the current zoom.
const PAN_SPEED: f32 = 400.;

#[derive(Resource, Default)]
pub struct View {
    pub selected: Option<u64>,
    pub following: bool,
    pub hover: Option<Action>,
    pub bounds: Option<Rect>,
    pub initialized: bool,
    pub group: Vec<u64>,
    drag_start: Option<Vec2>,
    pub marquee: Option<Rect>,
}

impl View {
    pub fn select(&mut self, id: Option<u64>, follow: bool) {
        self.group.clear();
        self.drag_start = None;
        self.marquee = None;
        self.selected = id;
        self.following = id.is_some() && follow;
        self.initialized = true;
    }

    fn select_area(&mut self, area: Rect, actors: impl Iterator<Item = (u64, Vec2)>) {
        let mut ids: Vec<_> = actors
            .filter_map(|(id, point)| area.contains(point).then_some(id))
            .collect();
        ids.sort_unstable();
        self.select(ids.first().copied(), false);
        if ids.len() > 1 {
            self.group = ids;
        }
    }

    fn next(&mut self, frame: &Snapshot) {
        if self.group.is_empty() {
            let mut ids = frame.characters.iter().map(|c| c.id);
            let next = self.selected.and_then(|selected| {
                ids.find(|&id| id == selected)?;
                ids.next()
            });
            self.select(
                next.or_else(|| frame.characters.first().map(|c| c.id)),
                true,
            );
        } else {
            let i = self
                .group
                .iter()
                .position(|&id| Some(id) == self.selected)
                .unwrap_or(0);
            self.selected = Some(self.group[(i + 1) % self.group.len()]);
        }
    }

    fn cycle(&mut self, ids: &[u64], follow: bool) {
        let index = self
            .selected
            .and_then(|id| ids.iter().position(|&i| i == id));
        let next = index.and_then(|i| ids.get(i + 1)).or_else(|| ids.first());
        self.select(next.copied(), follow);
    }

    fn reconcile(&mut self, frame: &Snapshot, controls_enabled: bool) {
        self.group.retain(|&id| frame.character(id).is_some());
        if let Some(id) = self.selected
            && frame.character(id).is_none()
        {
            self.selected = self.group.first().copied();
            self.following &= self.selected.is_some();
        }
        if self.group.len() < 2 {
            self.group.clear();
        }
        if controls_enabled
            && !self.initialized
            && let Some(c) = frame.characters.iter().find(|c| !c.dead)
        {
            self.select(Some(c.id), true);
        }
    }

    pub fn visible_crops<'a>(
        &self,
        frame: &'a Snapshot,
    ) -> impl Iterator<Item = &'a Crop> + Clone + use<'a> {
        let player = self
            .selected
            .and_then(|id| frame.character(id))
            .or_else(|| frame.characters.first())
            .map(|c| c.player);
        frame
            .crops
            .iter()
            .filter(move |crop| crop.player.is_none() || crop.player == player)
    }
}

#[derive(Component)]
pub struct MapCamera;

pub fn camera() -> impl Bundle {
    (
        Camera2d,
        IsDefaultUiCamera,
        MapCamera,
        Msaa::Off,
        Projection::Orthographic(OrthographicProjection {
            scale: 1. / 3.,
            ..OrthographicProjection::default_2d()
        }),
    )
}

#[derive(SystemParam)]
pub struct RenderAssets<'w> {
    images: ResMut<'w, Assets<Image>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<ColorMaterial>>,
}

pub fn load(
    mut commands: Commands,
    mut pending: ResMut<PendingAssets>,
    mut render: RenderAssets,
    old: Query<Entity, With<MapBlock>>,
    mut view: ResMut<View>,
    mut status: ResMut<Status>,
) {
    let Some(assets) = pending.0.take() else {
        return;
    };
    let decoded = Terrain::decode(&assets)
        .and_then(|map| Art::load(&assets, &mut render.images).map(|art| (map, art)));
    match decoded {
        Ok((map, art)) => {
            for entity in &old {
                commands.entity(entity).despawn();
            }
            view.bounds = Some(map.bounds);
            map.spawn(
                &mut commands,
                &mut render.images,
                &mut render.meshes,
                &mut render.materials,
            );
            commands.insert_resource(art);
        }
        Err(err) => {
            *status = Status::InvalidMap;
            error!("Map loading failed: {err:#}");
        }
    }
}

#[derive(Component)]
pub struct Actor {
    id: u64,
    from: Vec2,
    target: Vec2,
    progress: f32,
    facing: usize,
}

fn center(at: [f32; 2]) -> Vec2 {
    Vec2::from(at) * TILE + Vec2::splat(TILE * 0.5)
}

fn depth(position: Vec2) -> f32 {
    40. - position.y * 0.0001
}

pub fn sync(
    mut commands: Commands,
    world: Res<Snapshot>,
    config: Res<MapConfiguration>,
    art: Option<Res<Art>>,
    mut view: ResMut<View>,
    mut actors: Query<(Entity, &mut Actor, &Transform)>,
    mut known: Local<HashSet<u64>>,
) {
    let Some(art) = art else { return };
    if !world.is_changed() && !art.is_changed() {
        return;
    }
    view.reconcile(&world, config.controls_enabled);
    known.clear();
    for (entity, mut actor, transform) in &mut actors {
        let Some(c) = world.character(actor.id).filter(|c| !c.dead) else {
            commands.entity(entity).despawn();
            continue;
        };
        known.insert(actor.id);
        let target = center(c.position);
        if target != actor.target {
            let delta = target - actor.target;
            actor.facing = if delta.y > 0. {
                1
            } else if delta.y < 0. {
                0
            } else if delta.x > 0. {
                2
            } else {
                3
            };
            actor.from = transform.translation.truncate();
            actor.target = target;
            // A reconnect or a respawn should never drift across the world.
            actor.progress = if delta.abs().max_element() > TILE * 2. {
                1.
            } else {
                0.
            };
        }
    }
    for c in &world.characters {
        if c.dead || !known.insert(c.id) {
            continue;
        }
        let target = center(c.position);
        commands.spawn((
            Actor {
                id: c.id,
                from: target,
                target,
                progress: 1.,
                facing: 0,
            },
            Sprite::from_image(art.frame("idle_s", 0)),
            Transform::from_translation(target.extend(depth(target))),
        ));
    }
}

pub fn animate(
    time: Res<Time>,
    config: Res<MapConfiguration>,
    timeline: Res<Timeline>,
    art: Option<Res<Art>>,
    mut actors: Query<(&mut Actor, &mut Transform, &mut Sprite)>,
) {
    let Some(art) = art else { return };
    for (mut actor, mut transform, mut sprite) in &mut actors {
        let moving = actor.progress < 1.;
        if moving {
            actor.progress =
                (actor.progress + time.delta_secs() * config.tickrate.max(1) as f32).min(1.);
            let at = actor.from.lerp(actor.target, actor.progress);
            transform.translation = at.extend(depth(at));
        } else if transform.translation.truncate() != actor.target {
            transform.translation = actor.target.extend(depth(actor.target));
        }
        let tag = if moving {
            ["walk_s", "walk_n", "walk_e", "walk_w"][actor.facing]
        } else if let Some(tag) = timeline.actions.get(&actor.id) {
            *tag
        } else {
            ["idle_s", "idle_n", "idle_e", "idle_w"][actor.facing]
        };
        let image = art.frame(
            tag,
            (time.elapsed().as_millis() + u128::from(actor.id) * 83) as u32,
        );
        if sprite.image != image {
            sprite.image = image;
        }
    }
}

#[derive(Component)]
pub struct Plant;

pub fn crops(
    mut commands: Commands,
    world: Res<Snapshot>,
    view: Res<View>,
    art: Option<Res<Art>>,
    mut previous: Local<Vec<Crop>>,
    plants: Query<Entity, With<Plant>>,
) {
    let Some(art) = art else { return };
    if !world.is_changed() && !view.is_changed() && !art.is_changed() {
        return;
    }
    let visible = view.visible_crops(&world);
    if !art.is_changed() && visible.clone().eq(previous.iter()) {
        return;
    }
    previous.clear();
    for entity in &plants {
        commands.entity(entity).despawn();
    }
    for crop in visible {
        previous.push(crop.clone());
        if let Some(sprite) = art.plant(crop) {
            let height = sprite.rect.unwrap().height();
            let at = center(crop.position.map(f32::from)) + Vec2::Y * (height - TILE) * 0.5;
            commands.spawn((Plant, sprite, Transform::from_translation(at.extend(30.))));
        }
    }
}

fn hits(cursor: Vec2, actors: impl Iterator<Item = (u64, Vec2)>, scale: f32) -> Vec<u64> {
    let mut hits = vec![];
    let extent = Vec2::new(7., 10.).max(Vec2::splat(7. * scale));
    for (id, at) in actors {
        let delta = cursor - (at + Vec2::Y * 2.);
        if delta.abs().cmple(extent).all() {
            hits.push((delta.length_squared(), id));
        }
    }
    hits.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let nearest = hits.first().map_or(0., |v| v.0);
    hits.into_iter()
        .take_while(|v| v.0 <= nearest + 0.01)
        .map(|v| v.1)
        .collect()
}

#[derive(SystemParam)]
pub struct Input<'w, 's> {
    windows: Query<'w, 's, &'static Window>,
    time: Res<'w, Time>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    motion: Res<'w, AccumulatedMouseMotion>,
    scroll: Res<'w, AccumulatedMouseScroll>,
    targets: Query<
        'w,
        's,
        (
            &'static HudTarget,
            &'static ComputedNode,
            &'static UiGlobalTransform,
        ),
    >,
}

pub fn controls(
    mut view: ResMut<View>,
    world: Res<Snapshot>,
    config: Res<MapConfiguration>,
    input: Input,
    mut camera: Single<(&Camera, &mut Transform, &mut Projection), With<MapCamera>>,
    actors: Query<(&Actor, &Transform), Without<MapCamera>>,
    ui: Res<UiScale>,
) {
    let (camera, position, projection) = &mut *camera;
    let Projection::Orthographic(lens) = &mut **projection else {
        return;
    };
    if config.is_changed() {
        position.translation =
            center([config.camera_position.x, config.camera_position.y]).extend(0.);
        if let Some(id) = config.follow_id {
            view.select(Some(id), true);
        }
    }
    let viewport = camera
        .logical_viewport_size()
        .unwrap_or(Vec2::new(1280., 800.));
    let Input {
        windows,
        time,
        mouse,
        keys,
        motion,
        scroll,
        targets,
    } = input;
    if let Ok(window) = windows.single()
        && config.controls_enabled
    {
        let cursor = window.cursor_position();
        let hover = cursor.and_then(|cursor| {
            let point = cursor * window.scale_factor();
            targets
                .iter()
                .filter(|(_, node, tf)| node.contains_point(**tf, point))
                .max_by_key(|(target, _, _)| u8::from(target.0 != Action::Panel))
                .map(|(target, _, _)| target.0)
        });
        if view.hover != hover {
            view.hover = hover;
        }
        if keys.just_pressed(KeyCode::Escape) {
            view.select(None, false);
        } else if keys.just_pressed(KeyCode::Tab) {
            view.next(&world);
        } else if keys.just_pressed(KeyCode::KeyF) && view.selected.is_some() {
            view.following = !view.following;
        }
        if cursor.is_none() && view.drag_start.is_some() {
            view.drag_start = None;
            view.marquee = None;
        }
        if let Some(cursor) = cursor {
            let delta = (cursor - viewport * 0.5) * Vec2::new(1., -1.);
            if mouse.just_pressed(MouseButton::Left) {
                match hover {
                    Some(Action::Select(id)) => view.select(Some(id), true),
                    Some(Action::Close) => view.select(None, false),
                    Some(Action::Follow) => view.following = !view.following,
                    Some(_) => (),
                    None => view.drag_start = Some(cursor),
                }
            }
            if let Some(start) = view.drag_start {
                if cursor.distance_squared(start) > 16. || view.marquee.is_some() {
                    view.marquee = Some(Rect::from_corners(start, cursor));
                    view.following = false;
                }
                if mouse.just_released(MouseButton::Left) {
                    let positions = actors.iter().map(|(a, t)| (a.id, t.translation.truncate()));
                    let origin = position.translation.truncate();
                    if let Some(area) = view.marquee {
                        let to_world =
                            |p| origin + (p - viewport * 0.5) * Vec2::new(1., -1.) * lens.scale;
                        view.select_area(
                            Rect::from_corners(to_world(area.min), to_world(area.max)),
                            positions,
                        );
                    } else {
                        let ids = hits(origin + delta * lens.scale, positions, lens.scale);
                        view.cycle(&ids, false);
                    }
                }
            }
            if hover.is_none() && scroll.delta.y != 0. {
                let units = match scroll.unit {
                    MouseScrollUnit::Line => scroll.delta.y,
                    MouseScrollUnit::Pixel => scroll.delta.y / 64.,
                };
                let before = lens.scale;
                lens.scale = (before * 0.84f32.powf(units)).clamp(0.10, 4.);
                position.translation += (delta * (before - lens.scale)).extend(0.);
            }
        }
        let axis = |positive, negative| {
            f32::from(keys.pressed(positive)) - f32::from(keys.pressed(negative))
        };
        let direction = Vec2::new(
            axis(KeyCode::KeyD, KeyCode::KeyA),
            axis(KeyCode::KeyW, KeyCode::KeyS),
        );
        let mut pan = direction.normalize_or_zero() * PAN_SPEED * time.delta_secs();
        if cursor.is_some() && mouse.pressed(MouseButton::Middle) {
            pan += motion.delta * Vec2::new(-1., 1.);
        }
        if pan != Vec2::ZERO {
            view.following = false;
            position.translation += (pan * lens.scale).extend(0.);
        }
    }
    if view.following
        && let Some(id) = view.selected
        && let Some((_, t)) = actors.iter().find(|(a, _)| a.id == id)
    {
        let shift = hud::PANEL_WIDTH * ui.0 * 0.5 * lens.scale;
        position.translation = t.translation.truncate().extend(0.) + Vec3::X * shift;
    }
    if let Some(bounds) = view.bounds {
        // Stop the camera center at the map edge so edge tiles can be centered.
        position.translation = position
            .translation
            .truncate()
            .clamp(bounds.min, bounds.max)
            .extend(0.);
    }
}

#[derive(Component)]
pub struct Marker;

pub fn highlight(
    mut commands: Commands,
    view: Res<View>,
    actors: Query<(&Actor, &Transform), Without<Marker>>,
    mut marker: Query<(Entity, &mut Transform), With<Marker>>,
) {
    let Some((_, transform)) = actors.iter().find(|(a, _)| Some(a.id) == view.selected) else {
        for (entity, _) in &mut marker {
            commands.entity(entity).despawn();
        }
        return;
    };
    let at = transform.translation.truncate().extend(50.);
    if let Ok((_, mut tf)) = marker.single_mut() {
        tf.translation = at;
        return;
    }
    commands
        .spawn((
            Marker,
            Transform::from_translation(at),
            Visibility::Inherited,
        ))
        .with_children(|p| {
            for (color, pad) in [
                (Color::srgb_u8(48, 35, 29), 1.),
                (Color::srgb_u8(255, 218, 99), 0.),
            ] {
                let mut bar = |x, y, w, h| {
                    p.spawn((
                        Sprite::from_color(color, Vec2::new(w + pad * 2., h + pad * 2.)),
                        Transform::from_xyz(x, y, -pad),
                    ));
                };
                for x in [-1., 1.] {
                    for y in [-1., 1.] {
                        bar(x * 7., y * 10., 5., 1.);
                        bar(x * 9., y * 8.5, 1., 4.);
                    }
                }
                for i in 0..4 {
                    bar(0., 15. + i as f32, 1. + 2. * i as f32, 1.);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::Character;

    #[test]
    fn keyboard_and_mouse_pan_until_the_camera_center_reaches_the_edge() {
        use KeyCode::{KeyA, KeyD, KeyS, KeyW};
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_millis(150));
        let bounds = Rect::new(0., 0., 512., 512.);
        let mut view = View {
            bounds: Some(bounds),
            ..default()
        };
        view.select(Some(7), true);
        app.insert_resource(view)
            .insert_resource(time)
            .insert_resource(MapConfiguration::new(10, true, None, false))
            .init_resource::<Snapshot>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<AccumulatedMouseScroll>()
            .init_resource::<UiScale>()
            .add_systems(Update, controls);
        let window = app.world_mut().spawn(Window::default()).id();
        let cam = app.world_mut().spawn(camera()).id();
        app.update();
        let at = |app: &App| {
            app.world()
                .get::<Transform>(cam)
                .unwrap()
                .translation
                .truncate()
        };
        let pan = |app: &mut App, pressed: &[KeyCode]| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.release_all();
            for &key in pressed {
                keys.press(key);
            }
            app.update();
            at(app)
        };

        // Start at the center of the first tile. No mouse cursor is needed.
        let start = at(&app);
        assert_eq!(start, Vec2::splat(TILE * 0.5));
        assert_eq!(pan(&mut app, &[KeyA, KeyS]), bounds.min);
        let view = app.world().resource::<View>();
        assert!(!view.following);
        assert_eq!(view.selected, Some(7));
        let up = pan(&mut app, &[KeyW]);
        assert!(up.y > 0. && up.x == 0.);
        let right = pan(&mut app, &[KeyD]);
        assert_eq!(right, Vec2::splat(up.y));
        let diagonal = pan(&mut app, &[KeyW, KeyD]);
        assert!((diagonal.distance(right) - up.y).abs() < 0.001);
        assert_eq!(pan(&mut app, &[KeyW, KeyS, KeyA, KeyD]), diagonal);

        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .set_cursor_position(Some(Vec2::ONE));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Middle);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(-2048., 2048.);
        assert_eq!(pan(&mut app, &[]), bounds.max);
    }

    #[test]
    fn repeated_clicks_cycle_overlapping_sprites_in_id_order() {
        let mut view = View::default();
        let ids = hits(
            Vec2::ZERO,
            [(8, Vec2::ZERO), (9, Vec2::X * 4.), (2, Vec2::ZERO)].into_iter(),
            0.5,
        );
        for id in [2, 8, 2] {
            view.cycle(&ids, false);
            assert_eq!(view.selected, Some(id));
        }
        view.cycle(&[], false);
        assert!(view.selected.is_none());
    }

    #[test]
    fn a_box_selection_is_stable_when_a_member_leaves() {
        let mut frame = Snapshot {
            characters: [1, 9, 12, 14]
                .into_iter()
                .map(|id| Character { id, ..default() })
                .collect(),
            ..default()
        };
        let mut view = View::default();
        view.select_area(
            Rect::new(0., 0., 5., 5.),
            [
                (14, Vec2::splat(2.)),
                (9, Vec2::ONE),
                (12, Vec2::ONE),
                (1, Vec2::splat(8.)),
            ]
            .into_iter(),
        );
        assert_eq!(view.group, [9, 12, 14]);
        view.next(&frame);
        assert_eq!(view.selected, Some(12));
        frame.characters.retain(|c| c.id != 12);
        view.reconcile(&frame, true);
        assert_eq!(view.selected, Some(9));
        view.next(&frame);
        assert_eq!(view.selected, Some(14));
        view.next(&frame);
        assert_eq!(view.selected, Some(9));
        view.select(None, false);
        assert!(view.group.is_empty());
    }

    #[test]
    fn only_the_selected_players_private_plots_are_visible() {
        let frame = Snapshot {
            characters: [5, 6]
                .into_iter()
                .map(|id| Character {
                    id,
                    player: id,
                    ..default()
                })
                .collect(),
            crops: [None, Some(5), Some(6)]
                .into_iter()
                .map(|player| Crop {
                    player,
                    name: "Wheat".into(),
                    position: [1, 2],
                    stage: 0,
                    stages: 4,
                })
                .collect(),
            ..default()
        };
        let mut view = View::default();
        view.reconcile(&frame, false);
        assert_eq!(view.selected, None);
        for id in [5, 6] {
            view.select(Some(id), true);
            assert!(
                view.visible_crops(&frame)
                    .map(|crop| crop.player)
                    .eq([None, Some(id)])
            );
        }
    }

    #[test]
    fn dead_characters_remain_inspectable_until_removed() {
        let mut view = View::default();
        view.select(Some(4), true);
        let mut frame = Snapshot::default();
        frame.characters.push(Character {
            id: 4,
            dead: true,
            ..default()
        });
        view.reconcile(&frame, true);
        assert_eq!(view.selected, Some(4));
        frame.characters.clear();
        view.reconcile(&frame, true);
        assert_eq!(view.selected, None);
        assert!(!view.following);
    }
}
