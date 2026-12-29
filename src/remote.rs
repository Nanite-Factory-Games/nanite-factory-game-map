//! Outbound spectator feed. Keep the socket on the main thread for wasm.
//! Network events are consumed without blocking Bevy's update loop.
use crate::{
    Action, MapAssets, MapConfiguration, MapEvent, ServerInfo, TimelineFrame,
    snapshot::{Character, Snapshot},
};
use bevy::prelude::*;
use ewebsock::{WsEvent, WsMessage, WsReceiver, WsSender};
use std::collections::{HashMap, VecDeque};

#[derive(Resource, Default)]
pub struct PendingAssets(pub Option<MapAssets>);

#[derive(Resource, Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Status {
    #[default]
    Connecting,
    Loading,
    Live,
    Replay,
    #[cfg(not(target_arch = "wasm32"))]
    Demo,
    Disconnected,
    InvalidMap,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Connecting => "Connecting",
            Self::Loading => "Loading map",
            Self::Live => "Live",
            Self::Replay => "Replay",
            #[cfg(not(target_arch = "wasm32"))]
            Self::Demo => "Demo",
            Self::Disconnected => "Reconnecting",
            Self::InvalidMap => "Map unavailable",
        }
    }
}

pub struct Connection {
    info: ServerInfo,
    socket: Option<(WsSender, WsReceiver)>,
    retry: f32,
}

fn url(address: &str) -> String {
    let address = address.trim_end_matches('/');
    let with_scheme = if address.starts_with("ws://") || address.starts_with("wss://") {
        address.to_owned()
    } else {
        format!("ws://{address}")
    };
    if with_scheme.split_once("://").unwrap().1.contains('/') {
        with_scheme
    } else {
        format!("{with_scheme}/v1")
    }
}

impl Connection {
    pub fn new(info: ServerInfo) -> Self {
        Self {
            info,
            socket: None,
            retry: 0.,
        }
    }

    fn connect(&mut self) -> Result<(), String> {
        let mut options = ewebsock::Options::default();
        if let Some(token) = &self.info.token {
            options
                .additional_headers
                .push(("Authorization".into(), token.clone()));
        }
        self.socket = Some(ewebsock::connect(url(&self.info.url), options)?);
        Ok(())
    }

    fn lost(&mut self) {
        self.socket = None;
        self.retry = 2.;
    }
}

#[derive(Resource, Default)]
pub struct Timeline {
    pub frames: VecDeque<TimelineFrame>,
    pub actions: HashMap<u64, &'static str>,
    elapsed: f32,
}

fn action_tag(action: &Action, at: [f32; 2], target: crate::Vec2) -> &'static str {
    let (x, y) = (target.x - at[0], target.y - at[1]);
    match action {
        Action::Fishing if x < 0. => "fish_w",
        Action::Fishing => "fish_e",
        Action::Mining if y.abs() > x.abs() && y > 0. => "mine_n",
        Action::Mining if y.abs() > x.abs() => "mine_s",
        Action::Mining if x < 0. => "mine_w",
        Action::Mining => "mine_e",
    }
}

fn decode(bytes: &[u8]) -> Result<MapEvent, rkyv::rancor::Error> {
    // A websocket payload may start just after its unaligned frame header.
    let mut aligned;
    let data = if bytes
        .as_ptr()
        .cast::<rkyv::Archived<MapEvent>>()
        .is_aligned()
    {
        bytes
    } else {
        aligned = rkyv::util::AlignedVec::<16>::with_capacity(bytes.len());
        aligned.extend_from_slice(bytes);
        &aligned[..]
    };
    rkyv::from_bytes(data)
}

pub fn receive(
    connection: Option<NonSendMut<Connection>>,
    time: Res<Time<Real>>,
    mut status: ResMut<Status>,
    mut settings: ResMut<MapConfiguration>,
    mut assets: ResMut<PendingAssets>,
    mut timeline: ResMut<Timeline>,
    mut world: ResMut<Snapshot>,
) {
    let Some(mut link) = connection else { return };
    if link.socket.is_none() {
        link.retry -= time.delta_secs();
        if link.retry > 0. {
            return;
        }
        if let Err(err) = link.connect() {
            warn!("Visualizer connection failed: {err}");
            link.lost();
            *status = Status::Disconnected;
        }
        return;
    }
    // Keep only the latest complete snapshot in a backlog. Legacy timeline
    // frames are deltas, so they must be applied in sequence.
    let mut latest = None;
    while let Some(event) = link.socket.as_ref().and_then(|(_, rx)| rx.try_recv()) {
        match event {
            WsEvent::Opened => {
                *status = Status::Loading;
                *timeline = default();
            }
            WsEvent::Message(WsMessage::Text(text)) => latest = Some(text),
            WsEvent::Message(WsMessage::Binary(bytes)) => match decode(&bytes) {
                Ok(MapEvent::UpdateConfiguration(config)) => *settings = config,
                Ok(MapEvent::UpdateAssets(bundle)) => assets.0 = Some(bundle),
                Ok(MapEvent::TimelineFrame(frame)) => {
                    timeline.frames.push_back(frame);
                    *status = Status::Replay;
                }
                Ok(MapEvent::ClearTimeline) => {
                    *timeline = default();
                    *world = default();
                }
                Ok(MapEvent::UpdateServerInfo(info)) => {
                    *link = Connection::new(info);
                    *status = Status::Connecting;
                    return;
                }
                Ok(MapEvent::ConnectionClosed) => {
                    link.lost();
                    *status = Status::Disconnected;
                    return;
                }
                Err(err) => warn!("Invalid map event: {err}"),
            },
            WsEvent::Closed | WsEvent::Error(_) => {
                if let WsEvent::Error(err) = event {
                    warn!("Visualizer disconnected: {err}");
                }
                link.lost();
                *status = Status::Disconnected;
                return;
            }
            _ => (),
        }
    }
    if let Some(text) = latest {
        match serde_json::from_str::<Snapshot>(&text) {
            Ok(frame) => {
                *world = frame;
                if *status != Status::InvalidMap {
                    status.set_if_neq(Status::Live);
                }
            }
            Err(err) => warn!("Invalid character snapshot: {err}"),
        }
    }
}

pub fn replay(
    mut timeline: ResMut<Timeline>,
    time: Res<Time>,
    config: Res<MapConfiguration>,
    mut world: ResMut<Snapshot>,
) {
    #[cfg(target_arch = "wasm32")]
    crate::wasm_api::drain_frames(&mut timeline.frames);
    if timeline.frames.is_empty() && timeline.actions.is_empty() {
        return;
    }
    let interval = 1. / config.tickrate.clamp(1, 120) as f32;
    timeline.elapsed += time.delta_secs();
    while timeline.elapsed >= interval {
        timeline.actions.clear();
        let Some(frame) = timeline.frames.pop_front() else {
            timeline.elapsed = 0.;
            break;
        };
        timeline.elapsed -= interval;
        for (&id, at) in &frame.character_movements {
            if let Some(c) = world.characters.iter_mut().find(|c| c.id == id) {
                c.position = [at.x, at.y];
            } else {
                world.characters.push(Character {
                    id,
                    position: [at.x, at.y],
                    ..default()
                });
            }
        }
        world.characters.sort_by_key(|c| c.id);
        for (&id, (action, target)) in &frame.character_actions {
            if let Some(c) = world.character(id) {
                timeline
                    .actions
                    .insert(id, action_tag(action, c.position, *target));
            }
        }
        world.tick += 1;
        if config.loop_timeline {
            timeline.frames.push_back(frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_moves_sparse_ids_and_expires_actions() {
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_millis(100));
        app.insert_resource(time)
            .insert_resource(MapConfiguration::new(10, true, None, false))
            .init_resource::<Timeline>()
            .init_resource::<Snapshot>()
            .add_systems(Update, replay);
        let mut frame = TimelineFrame::default();
        frame
            .character_movements
            .insert(41, crate::Vec2::new(2., 3.));
        frame
            .character_actions
            .insert(41, (Action::Mining, crate::Vec2::new(2., 4.)));
        app.world_mut()
            .resource_mut::<Timeline>()
            .frames
            .push_back(frame);
        app.update();
        let snapshot = app.world().resource::<Snapshot>();
        assert_eq!(snapshot.character(41).unwrap().position, [2., 3.]);
        assert_eq!(app.world().resource::<Timeline>().actions[&41], "mine_n");
        app.update();
        assert!(app.world().resource::<Timeline>().actions.is_empty());
    }

    #[test]
    fn configuration_can_start_inside_a_websocket_buffer() {
        let event = MapEvent::UpdateConfiguration(MapConfiguration::new(10, true, Some(2), false));
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&event).unwrap();
        let mut data = vec![0u8; 2];
        data.extend_from_slice(&bytes);
        for payload in [&bytes[..], &data[2..]] {
            let MapEvent::UpdateConfiguration(config) = decode(payload).unwrap() else {
                panic!()
            };
            assert_eq!(config.follow_id, Some(2));
        }
    }

    #[test]
    fn accepts_bare_addresses_schemes_and_explicit_paths() {
        assert_eq!(url("127.0.0.1:8080"), "ws://127.0.0.1:8080/v1");
        assert_eq!(url("wss://example.test/"), "wss://example.test/v1");
        assert_eq!(url("ws://localhost:8080/v1"), "ws://localhost:8080/v1");
        assert_eq!(
            url("wss://example.test/maps/game"),
            "wss://example.test/maps/game"
        );
    }
}
