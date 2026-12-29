fn main() -> anyhow::Result<()> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let address = std::env::args()
            .nth(1)
            .unwrap_or_else(|| "ws://127.0.0.1:8080/v1".into());
        if address == "--demo" {
            return nanite_factory_game_map::app::demo();
        }
        nanite_factory_game_map::app::start_from_server_info(address, None, None)?;
    }
    Ok(())
}
