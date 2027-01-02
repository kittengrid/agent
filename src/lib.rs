use std::net::SocketAddr;

use kittengrid_core::management::{authenticate, ManagementState, Verifier};
use std::fmt;
use std::sync::Arc;
use tower_http::trace::TraceLayer;
mod api_error;
#[cfg(feature = "terminal")]
mod binary_utils;
pub mod config;
pub mod data_dir;
mod endpoints;
pub mod kittengrid_api;
pub mod login;
pub mod process_controller;
pub use kittengrid_core::repository;
pub mod utils;
use axum::{
    routing::{get, post},
    Router,
};
pub mod kittengrid_agent;
pub mod persisted_buf_reader_broadcaster;
pub mod service;
#[cfg(feature = "terminal")]
pub mod ttyd;

// Preserve the agent's public tunnel API for existing callers.
pub use kittenguard;

extern crate alloc;

extern crate log;

#[derive(Clone, Debug, serde::Serialize)]
pub struct TerminalCapability {
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl Default for TerminalCapability {
    fn default() -> Self {
        Self {
            available: false,
            url: None,
        }
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Capabilities {
    pub version: u8,
    pub terminal: TerminalCapability,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            version: 1,
            terminal: TerminalCapability::default(),
        }
    }
}

pub struct AxumState {
    services: Arc<crate::service::Services>,
    capabilities: Capabilities,
    management: Option<Verifier>,
    managed_services: bool,
    shutdown: Option<tokio_util::sync::CancellationToken>,
}

impl ManagementState for AxumState {
    fn verifier(&self) -> Option<&Verifier> {
        self.management.as_ref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum HealthStatus {
    Healthy,
    Unhealthy,
}

impl fmt::Display for HealthStatus {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            HealthStatus::Healthy => write!(f, "healthy"),
            HealthStatus::Unhealthy => write!(f, "unhealthy"),
        }
    }
}

pub fn router(state: AxumState) -> Router {
    let state = Arc::new(state);
    let management = Router::new()
        .route("/sys/shutdown", post(endpoints::sys::shutdown))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            authenticate::<AxumState>,
        ));

    // Only health probes and browser routes use the unsigned router. Browser
    // authorization remains at the edge, not in the Rails signing protocol.
    Router::new()
        .merge(management)
        .route("/sys/hello", get(endpoints::sys::hello))
        .route(
            "/public/capabilities",
            get(endpoints::public::capabilities::index),
        )
        .route("/public/services", get(endpoints::public::services::index))
        .route(
            "/public/services/{id}/stdout",
            get(endpoints::public::services::stdout),
        )
        .route(
            "/public/services/{id}/stderr",
            get(endpoints::public::services::stderr),
        )
        .route(
            "/public/services/{id}/combined_output",
            get(endpoints::public::services::combined_output),
        )
        .route(
            "/public/services/{id}/stop",
            post(endpoints::public::services::stop),
        )
        .route(
            "/public/services/{id}/start",
            post(endpoints::public::services::start),
        )
        .with_state(state)
        .layer(TraceLayer::new_for_http())
}

pub async fn launch(
    listener: tokio::net::TcpListener,
    services: Arc<crate::service::Services>,
    capabilities: Capabilities,
    management: Option<Verifier>,
    managed_services: bool,
    shutdown: Option<tokio_util::sync::CancellationToken>,
) {
    let state = AxumState {
        services,
        capabilities,
        management,
        managed_services,
        shutdown,
    };
    axum::serve(
        listener,
        router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .unwrap();
}

#[cfg(test)]
pub mod test_utils;
