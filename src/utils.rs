use crate::config::get_config;
use std::{thread, time};

#[allow(dead_code)]
pub fn sleep(secs: u64) {
    let secs = time::Duration::from_secs(secs);
    thread::sleep(secs);
}

pub fn initialize_logger() {
    let config = get_config();
    println!("Initializing logger with level: {:?}", config);

    kittengrid_core::initialize_logger(&config.log_level);
}
