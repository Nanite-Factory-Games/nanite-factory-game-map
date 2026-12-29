//! The unit sheet is retained across movement ticks. Only the counter and
//! coordinates change while walking. Hovering reads the selected snapshot.
use crate::{
    MapConfiguration,
    art::{self, Art},
    remote::Status,
    scene::{MapCamera, View},
    snapshot::{Character, Snapshot},
    tilemap::TILE,
};
use bevy::{ecs::system::SystemParam, prelude::*};

pub const PANEL_WIDTH: f32 = 332.;
const INK: Color = Color::srgb_u8(15, 24, 31);
const PANEL: Color = Color::srgb_u8(27, 41, 49);
const RAISED: Color = Color::srgb_u8(40, 57, 65);
const EDGE: Color = Color::srgb_u8(68, 89, 94);
const GOLD: Color = Color::srgb_u8(255, 208, 113);
const PAPER: Color = Color::srgb_u8(248, 244, 220);
const MUTED: Color = Color::srgb_u8(168, 190, 188);
const MINT: Color = Color::srgb_u8(115, 227, 175);
const CORAL: Color = Color::srgb_u8(255, 125, 118);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Panel,
    Close,
    Follow,
    Select(u64),
    Slot(usize),
}

#[derive(Component)]
pub struct HudTarget(pub Action);

#[derive(Component)]
pub struct Root;
#[derive(Component)]
pub enum Readout {
    Tick,
    Coordinates,
    Cooldown(usize),
    Detail,
}
#[derive(Component)]
pub struct Highlight(Color);

#[derive(Resource)]
pub struct Fonts {
    normal: Handle<Font>,
    bold: Handle<Font>,
}

impl Fonts {
    fn label(&self, text: impl Into<String>, size: f32, color: Color, bold: bool) -> impl Bundle {
        let font = if bold { &self.bold } else { &self.normal };
        (
            Text::new(text),
            TextFont::from_font_size(size).with_font(font.clone()),
            TextColor(color),
            TextLayout::no_wrap(),
        )
    }
}

pub fn fonts(mut commands: Commands, mut assets: ResMut<Assets<Font>>) {
    commands.insert_resource(Fonts {
        normal: assets.add(Font::from_bytes(
            include_bytes!("../fonts/NotoSans-Regular.ttf").to_vec(),
        )),
        bold: assets.add(Font::from_bytes(
            include_bytes!("../fonts/NotoSans-Bold.ttf").to_vec(),
        )),
    });
}

fn row(gap: f32) -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: px(gap),
        ..default()
    }
}

fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(gap),
        ..default()
    }
}

fn size(w: f32, h: f32) -> Node {
    Node {
        width: px(w),
        height: px(h),
        flex_shrink: 0.,
        ..default()
    }
}

fn block(bg: Color, border: Color) -> impl Bundle {
    (BackgroundColor(bg), BorderColor::all(border))
}

fn surface(mut node: Node) -> impl Bundle {
    node.position_type = PositionType::Absolute;
    node.border = UiRect::all(px(2));
    node.border_radius = BorderRadius::all(px(9));
    (
        Root,
        HudTarget(Action::Panel),
        node,
        block(PANEL, INK),
        BoxShadow::new(
            Color::srgba(0.02, 0.05, 0.07, 0.36),
            px(0),
            px(4),
            px(0),
            px(8),
        ),
    )
}

fn line(p: &mut ChildSpawnerCommands) {
    p.spawn((
        Node {
            height: px(1),
            ..default()
        },
        BackgroundColor(EDGE),
    ));
}

fn spacer(p: &mut ChildSpawnerCommands) {
    p.spawn(Node {
        flex_grow: 1.,
        ..default()
    });
}

fn portrait(p: &mut ChildSpawnerCommands, art: &Art, width: f32, dead: bool) {
    let mut image = ImageNode::new(art.frame("idle_s", 0));
    image.rect = Some(Rect::new(12., 11., 36., 35.));
    if dead {
        image.color = MUTED;
    }
    p.spawn((size(width, width), image));
}

fn header(commands: &mut Commands, f: &Fonts, art: Option<&Art>, status: Status) {
    let state_color = match status {
        Status::Live => MINT,
        Status::Disconnected | Status::InvalidMap => CORAL,
        _ => GOLD,
    };
    commands
        .spawn(surface(Node {
            left: px(18),
            top: px(18),
            padding: UiRect::axes(px(14), px(10)),
            ..row(10.)
        }))
        .with_children(|p| {
            if let Some(art) = art {
                p.spawn((size(28., 28.), art::icon(&art.tools, 2, 0)));
            }
            p.spawn(f.label("Nanite Factory", 17., PAPER, true));
            p.spawn((size(1., 19.), BackgroundColor(EDGE)));
            p.spawn((
                Node {
                    border_radius: BorderRadius::MAX,
                    ..size(7., 7.)
                },
                BackgroundColor(state_color),
            ));
            p.spawn(f.label(status.label(), 13., state_color, true));
            p.spawn((Readout::Tick, f.label("", 13., MUTED, false)));
        });
}

fn roster(commands: &mut Commands, f: &Fonts, art: &Art, world: &Snapshot, view: &View) {
    if world.characters.is_empty() {
        return;
    }
    commands
        .spawn(surface(Node {
            left: px(18),
            top: px(84),
            padding: UiRect::all(px(6)),
            ..column(5.)
        }))
        .with_children(|p| {
            for c in &world.characters {
                let chosen = view.selected == Some(c.id);
                let border = if chosen {
                    GOLD
                } else if view.group.contains(&c.id) {
                    MINT
                } else {
                    EDGE
                };
                p.spawn((
                    HudTarget(Action::Select(c.id)),
                    Highlight(border),
                    Node {
                        border: UiRect::all(px(2)),
                        border_radius: BorderRadius::all(px(5)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..size(55., 54.)
                    },
                    block(
                        if chosen {
                            Color::srgb_u8(81, 65, 44)
                        } else {
                            RAISED
                        },
                        border,
                    ),
                ))
                .with_children(|p| {
                    portrait(p, art, 44., c.dead);
                    p.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(-1),
                            bottom: px(-1),
                            padding: UiRect::horizontal(px(4)),
                            border_radius: BorderRadius::all(px(3)),
                            ..default()
                        },
                        BackgroundColor(INK),
                        f.label(
                            c.id.to_string(),
                            11.,
                            if chosen { GOLD } else { PAPER },
                            true,
                        ),
                    ));
                    p.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            right: px(4),
                            top: px(4),
                            border_radius: BorderRadius::MAX,
                            ..size(6., 6.)
                        },
                        BackgroundColor(if c.dead { CORAL } else { MINT }),
                    ));
                });
            }
        });
}

fn section(p: &mut ChildSpawnerCommands, f: &Fonts, name: &str, suffix: &str) {
    p.spawn(row(8.)).with_children(|p| {
        p.spawn(f.label(name, 16., GOLD, true));
        spacer(p);
        p.spawn(f.label(suffix, 12., MUTED, true));
    });
}

fn xp_column() -> Node {
    Node {
        width: px(84),
        justify_content: JustifyContent::End,
        ..row(0.)
    }
}

fn skills(p: &mut ChildSpawnerCommands, f: &Fonts, c: &Character) {
    p.spawn(Node {
        padding: UiRect::right(px(8)),
        ..row(8.)
    })
    .with_children(|p| {
        p.spawn(f.label("Skills", 16., GOLD, true));
        spacer(p);
        p.spawn(f.label("LEVEL", 12., MUTED, true));
        p.spawn(xp_column()).with_children(|p| {
            p.spawn(f.label("XP", 12., MUTED, true));
        });
    });
    p.spawn(column(0.)).with_children(|p| {
        for (i, stat) in c.skills.iter().enumerate() {
            p.spawn((
                Node {
                    height: px(23),
                    padding: UiRect::horizontal(px(8)),
                    ..row(8.)
                },
                BackgroundColor(if i % 2 == 0 { RAISED } else { PANEL }),
            ))
            .with_children(|p| {
                p.spawn(f.label(&stat.name, 13., PAPER, false));
                p.spawn((Readout::Cooldown(i), f.label("", 11., GOLD, false)));
                spacer(p);
                p.spawn(f.label(stat.level.to_string(), 13., MINT, true));
                p.spawn(xp_column()).with_children(|p| {
                    p.spawn(f.label(group(stat.xp.into()), 12., MUTED, false));
                });
            });
        }
    });
}

fn inventory(p: &mut ChildSpawnerCommands, f: &Fonts, art: &Art, c: &Character) {
    let used = c.inventory.iter().flatten().count();
    section(
        p,
        f,
        "Inventory",
        &format!("{used} / {} SLOTS", c.inventory.len()),
    );
    p.spawn(Node {
        display: Display::Grid,
        grid_template_columns: RepeatedGridTrack::flex(4, 1.0),
        row_gap: px(6),
        column_gap: px(6),
        ..default()
    })
    .with_children(|p| {
        for (i, slot) in c.inventory.iter().enumerate() {
            let border = if slot.is_some() {
                EDGE
            } else {
                Color::srgb_u8(45, 65, 71)
            };
            p.spawn((
                HudTarget(Action::Slot(i)),
                Highlight(border),
                Node {
                    height: px(48),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(5)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                block(if slot.is_some() { RAISED } else { INK }, border),
            ))
            .with_children(|p| {
                let Some(stack) = slot else { return };
                if let Some(icon) = art.icon(&stack.name) {
                    p.spawn((size(32., 32.), icon));
                } else {
                    p.spawn(f.label(
                        stack.name.chars().take(4).collect::<String>(),
                        13.,
                        PAPER,
                        true,
                    ));
                }
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        bottom: px(1),
                        right: px(2),
                        padding: UiRect::horizontal(px(3)),
                        border_radius: BorderRadius::all(px(3)),
                        ..default()
                    },
                    BackgroundColor(INK),
                    f.label(amount(stack.amount), 11., PAPER, true),
                ));
            });
        }
    });
    p.spawn((
        Readout::Detail,
        f.label("Hover an item for details", 13., MUTED, false),
    ));
}

fn sheet(commands: &mut Commands, f: &Fonts, art: &Art, c: &Character, following: bool) {
    commands
        .spawn(surface(Node {
            right: px(18),
            top: px(18),
            width: px(PANEL_WIDTH),
            padding: UiRect::all(px(16)),
            ..column(10.)
        }))
        .with_children(|p| {
            p.spawn(row(12.)).with_children(|p| {
                p.spawn((
                    Node {
                        border: UiRect::all(px(2)),
                        border_radius: BorderRadius::all(px(6)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..size(62., 62.)
                    },
                    block(RAISED, GOLD),
                ))
                .with_children(|p| portrait(p, art, 57., c.dead));
                p.spawn(column(2.)).with_children(|p| {
                    p.spawn(f.label(format!("Nanite #{}", c.id), 21., PAPER, true));
                    if !c.skills.is_empty() {
                        p.spawn(f.label(
                            format!("Player {}    /    Party {}", c.player, c.party),
                            12.,
                            MUTED,
                            false,
                        ));
                    }
                    p.spawn((Readout::Coordinates, f.label("", 12., MUTED, false)));
                });
                spacer(p);
                p.spawn((
                    HudTarget(Action::Close),
                    Highlight(EDGE),
                    Node {
                        align_self: AlignSelf::Start,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(5)),
                        ..size(25., 25.)
                    },
                    block(RAISED, EDGE),
                ))
                .with_children(|p| {
                    p.spawn(f.label("×", 17., PAPER, true));
                });
            });
            p.spawn(row(7.)).with_children(|p| {
                if !c.skills.is_empty() {
                    p.spawn((size(20., 20.), art::icon(&art.ui, 0, 0)));
                    p.spawn(f.label(
                        if c.dead {
                            "Dead".into()
                        } else {
                            format!("{} HP", c.hp)
                        },
                        15.,
                        if c.dead { CORAL } else { PAPER },
                        true,
                    ));
                }
                spacer(p);
                let border = if following { MINT } else { EDGE };
                p.spawn((
                    HudTarget(Action::Follow),
                    Highlight(border),
                    Node {
                        padding: UiRect::axes(px(9), px(4)),
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(4)),
                        ..row(8.)
                    },
                    block(RAISED, border),
                ))
                .with_children(|p| {
                    p.spawn(f.label(
                        if following { "Following" } else { "Follow" },
                        12.,
                        if following { MINT } else { PAPER },
                        true,
                    ));
                    p.spawn(f.label("F", 11., MUTED, true));
                });
            });
            line(p);
            if c.skills.is_empty() && c.inventory.is_empty() {
                p.spawn(f.label("This replay only includes positions.", 13., MUTED, false));
            } else {
                skills(p, f, c);
                line(p);
                inventory(p, f, art, c);
            }
        });
}

fn hints(commands: &mut Commands, f: &Fonts, grouped: bool) {
    commands.spawn((
        Root,
        CropTip,
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            left: px(18),
            bottom: px(78),
            padding: UiRect::axes(px(14), px(9)),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(8)),
            ..default()
        },
        block(PANEL, INK),
        f.label("", 14., MINT, true),
    ));
    commands
        .spawn(surface(Node {
            left: px(18),
            bottom: px(18),
            padding: UiRect::axes(px(12), px(9)),
            ..row(9.)
        }))
        .with_children(|p| {
            for (key, hint) in [
                ("Tab", if grouped { "Group" } else { "Next" }),
                ("WASD / MMB", "Pan"),
                ("Wheel", "Zoom"),
                ("Esc", "Clear"),
            ] {
                p.spawn((
                    Node {
                        padding: UiRect::axes(px(5), px(2)),
                        border_radius: BorderRadius::all(px(3)),
                        ..default()
                    },
                    BackgroundColor(RAISED),
                    f.label(key, 11., PAPER, true),
                ));
                p.spawn(f.label(hint, 12., MUTED, false));
            }
        });
}

#[derive(Component)]
pub struct Marquee;

pub fn marquee(
    mut commands: Commands,
    view: Res<View>,
    scale: Res<UiScale>,
    mut overlay: Query<(Entity, &mut Node), With<Marquee>>,
) {
    if !view.is_changed() && !scale.is_changed() {
        return;
    }
    let Some(rect) = view.marquee else {
        if let Ok((id, _)) = overlay.single() {
            commands.entity(id).despawn();
        }
        return;
    };
    let layout = Node {
        position_type: PositionType::Absolute,
        left: px(rect.min.x / scale.0),
        top: px(rect.min.y / scale.0),
        width: px(rect.width() / scale.0),
        height: px(rect.height() / scale.0),
        border: UiRect::all(px(1.5)),
        ..default()
    };
    if let Ok((_, mut node)) = overlay.single_mut() {
        *node = layout;
    } else {
        commands.spawn((Marquee, layout, block(MINT.with_alpha(0.15), MINT)));
    }
}

#[derive(Component)]
pub struct CropTip;

/// Only the selected player's private fields are drawn or hit-tested.
pub fn crop_tip(
    view: Res<View>,
    world: Res<Snapshot>,
    camera: Single<(&Camera, &Transform, &Projection), With<MapCamera>>,
    window: Option<Single<&Window>>,
    mut tip: Query<(&mut Node, &mut Text), With<CropTip>>,
) {
    let Ok((mut node, mut text)) = tip.single_mut() else {
        return;
    };
    let (camera, transform, projection) = *camera;
    let under_cursor = || {
        let Projection::Orthographic(lens) = projection else {
            return None;
        };
        let cursor = window?.cursor_position()?;
        let delta = (cursor - camera.logical_viewport_size()? * 0.5) * Vec2::new(1., -1.);
        let tile = ((transform.translation.truncate() + delta * lens.scale) / TILE).floor();
        view.visible_crops(&world)
            .find(|crop| crop.position.map(f32::from) == tile.to_array())
    };
    let crop = under_cursor().filter(|_| view.hover.is_none());
    let display = if crop.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
    if let Some(crop) = crop {
        let scope = if crop.player.is_some() {
            "Private"
        } else {
            "Public"
        };
        let growth = if crop.stage >= crop.stages {
            "Mature"
        } else {
            "Growth"
        };
        let value = format!(
            "{}     {growth}  {} / {}     {scope}",
            crop.name, crop.stage, crop.stages
        );
        if text.0 != value {
            text.0 = value;
        }
    }
}

#[derive(Default)]
pub struct Layout {
    roster: Vec<(u64, bool)>,
    group: Vec<u64>,
    sheet: Option<Character>,
    following: bool,
    status: Option<Status>,
}

pub fn resize(
    camera: Single<&Camera, With<MapCamera>>,
    world: Res<Snapshot>,
    view: Res<View>,
    mut scale: ResMut<UiScale>,
) {
    if let Some(size) = camera.logical_viewport_size() {
        let extra = view
            .selected
            .and_then(|id| world.character(id))
            .map_or(0, |c| c.inventory.len().div_ceil(4).saturating_sub(3));
        let ratio = (size.y / (728. + extra as f32 * 54.))
            .min(size.x / 780.)
            .min(1.);
        if ratio > 0. && scale.0 != ratio {
            scale.0 = ratio;
        }
    }
}

#[derive(SystemParam)]
pub struct HudResources<'w> {
    art: Option<Res<'w, Art>>,
    fonts: Res<'w, Fonts>,
    status: Res<'w, Status>,
    config: Res<'w, MapConfiguration>,
}

pub fn draw(
    mut commands: Commands,
    roots: Query<Entity, With<Root>>,
    resources: HudResources,
    view: Res<View>,
    world: Res<Snapshot>,
    mut previous: Local<Layout>,
) {
    let HudResources {
        art,
        fonts,
        status,
        config,
    } = resources;
    let art_changed = art.as_ref().is_some_and(|a| a.is_changed());
    if !(world.is_changed()
        || view.is_changed()
        || status.is_changed()
        || config.is_changed()
        || art_changed)
    {
        return;
    }
    let selected = view.selected.and_then(|id| world.character(id));
    // Only the coordinate readout changes when walking. Compare borrowed
    // data so movement doesn't allocate a copy of the inventory or skills.
    if let (Some(current), Some(last)) = (selected, &mut previous.sheet) {
        last.position = current.position;
        for (old, new) in last.skills.iter_mut().zip(&current.skills) {
            old.ready_at = new.ready_at;
        }
    }
    let roster_entries = world.characters.iter().map(|c| (c.id, c.dead));
    if !art_changed
        && !config.is_changed()
        && previous.status == Some(*status)
        && previous.following == view.following
        && previous.group == view.group
        && previous.sheet.as_ref() == selected
        && roster_entries.clone().eq(previous.roster.iter().copied())
    {
        return;
    }
    for entity in &roots {
        commands.entity(entity).despawn();
    }
    header(&mut commands, &fonts, art.as_deref(), *status);
    if let Some(art) = art.as_deref() {
        if config.controls_enabled {
            roster(&mut commands, &fonts, art, &world, &view);
            hints(&mut commands, &fonts, !view.group.is_empty());
        }
        if let Some(c) = selected {
            sheet(&mut commands, &fonts, art, c, view.following);
        }
    }
    previous.roster.clear();
    previous.roster.extend(roster_entries);
    previous.group.clone_from(&view.group);
    previous.sheet = selected.cloned();
    previous.following = view.following;
    previous.status = Some(*status);
}

pub fn hover(
    view: Res<View>,
    world: Res<Snapshot>,
    mut texts: Query<(&mut Text, &Readout)>,
    mut borders: Query<(&mut BorderColor, &HudTarget, &Highlight)>,
) {
    let selected = view.selected.and_then(|id| world.character(id));
    for (mut text, kind) in &mut texts {
        if !(world.is_changed() || view.is_changed() || text.is_added()) {
            continue;
        }
        let value = match (kind, selected) {
            (Readout::Tick, _) => format!("Tick {}", group(world.tick)),
            (Readout::Coordinates, Some(c)) => {
                format!("X {:.0}    Y {:.0}", c.position[0], c.position[1])
            }
            (Readout::Cooldown(i), Some(c)) => {
                let remaining = c.skills[*i].ready_at.saturating_sub(world.tick);
                match remaining {
                    0 => String::new(),
                    1 => "1 tick".into(),
                    n => format!("{n} ticks"),
                }
            }
            (Readout::Detail, Some(c)) => {
                let item = match view.hover {
                    Some(Action::Slot(id)) => c.inventory.get(id).and_then(Option::as_ref),
                    _ => None,
                };
                item.map_or_else(
                    || "Hover an item for details".to_owned(),
                    |item| {
                        format!(
                            "{}   ×   {}",
                            item_name(&item.name),
                            group(item.amount.into())
                        )
                    },
                )
            }
            _ => continue,
        };
        if text.0 != value {
            text.0 = value;
        }
    }
    for (mut border, target, base) in &mut borders {
        if !view.is_changed() && !border.is_added() {
            continue;
        }
        let next = if view.hover == Some(target.0) {
            GOLD
        } else {
            base.0
        };
        border.set_if_neq(BorderColor::all(next));
    }
}

fn item_name(name: &str) -> String {
    let mut out = String::new();
    for ch in name.replace("Emtpy", "Empty").chars() {
        if ch.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

fn group(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn amount(n: u32) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{}k", n / 1_000),
        1_000_000..=999_999_999 => format!("{}m", n / 1_000_000),
        _ => format!("{}b", n / 1_000_000_000),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_amount_and_engine_names_are_readable() {
        assert_eq!(group(u32::MAX.into()), "4,294,967,295");
        assert_eq!(item_name("WateringCanEmtpy"), "Watering Can Empty");
        assert_eq!(item_name("IronSword"), "Iron Sword");
    }
}
