use std::sync::Once;

/// Initialize the process logger once, falling back to INFO for invalid levels.
pub fn initialize_logger(level: &str) {
    static INIT_LOGGER: Once = Once::new();
    INIT_LOGGER.call_once(|| {
        let parsed = level.parse::<log::LevelFilter>().ok();
        env_logger::Builder::new()
            .filter_level(parsed.unwrap_or(log::LevelFilter::Info))
            .init();
        if parsed.is_none() {
            log::error!("Invalid log level: {level}; setting log level to INFO");
        }
    });
}
