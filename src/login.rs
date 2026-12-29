use crate::config::Config;
pub use kittengrid_core::LoginOptions;

pub async fn run(config: &Config, options: &LoginOptions) -> Result<(), String> {
    kittengrid_core::login(&config.credentials(), options)
        .await
        .map_err(|error| error.to_string())
}
