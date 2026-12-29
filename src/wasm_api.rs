use crate::{MapAssets, MapConfiguration, TimelineFrame};
use std::{cell::RefCell, collections::VecDeque};
use wasm_bindgen::{JsValue, prelude::wasm_bindgen};

thread_local! {
    static FRAMES: RefCell<VecDeque<TimelineFrame>> = const { RefCell::new(VecDeque::new()) };
}

pub fn drain_frames(queue: &mut VecDeque<TimelineFrame>) {
    FRAMES.with_borrow_mut(|input| queue.append(input));
}

#[wasm_bindgen]
pub fn start_from_configuration(
    configuration: JsValue,
    assets: JsValue,
    canvas_id: Option<String>,
) -> Result<(), JsValue> {
    let config: MapConfiguration = serde_wasm_bindgen::from_value(configuration)?;
    let assets: MapAssets = serde_wasm_bindgen::from_value(assets)?;
    crate::app::start_from_configuration(config, assets, canvas_id);
    Ok(())
}

#[wasm_bindgen]
pub fn submit_timeline_frame(frame: JsValue) -> Result<(), JsValue> {
    let frame = serde_wasm_bindgen::from_value(frame)?;
    FRAMES.with_borrow_mut(|frames| frames.push_back(frame));
    Ok(())
}

#[wasm_bindgen]
pub fn start_from_server_info(
    url: String,
    token: Option<String>,
    canvas_id: Option<String>,
) -> Result<(), JsValue> {
    crate::app::start_from_server_info(url, token, canvas_id)
        .map_err(|e| JsValue::from_str(&e.to_string()))
}
