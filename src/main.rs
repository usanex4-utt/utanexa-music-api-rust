mod auth;
mod error;
mod routes;

use axum::http::{header, HeaderName, Method};
use sqlx::postgres::PgPoolOptions;
use std::{collections::HashMap, env, sync::Arc, time::Duration};
use tokio::sync::RwLock;
use tower_http::cors::{Any, CorsLayer};

#[derive(Clone)]
pub struct AppState {
    pub db: sqlx::PgPool,
    pub admin_key: Option<Arc<str>>,
    pub trending_cache: Arc<RwLock<HashMap<String, routes::trending::Cached>>>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port: u16 = match env::var("PORT") {
        Ok(value) if !value.is_empty() => value.parse().map_err(|_| "Invalid PORT")?,
        _ => 10000,
    };

    // Accept the SQLAlchemy-style URL shared with the FastAPI service.
    let url = env::var("DATABASE_URL")
        .map_err(|_| "DATABASE_URL is required")?
        .replacen("postgresql+psycopg://", "postgresql://", 1);

    let state = AppState {
        // Lazy: /health stays up even if the database is briefly unreachable.
        db: PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(5))
            .connect_lazy(&url)?,
        admin_key: env::var("MUSIC_ADMIN_KEY")
            .ok()
            .filter(|key| !key.is_empty())
            .map(Into::into),
        trending_cache: Arc::default(),
    };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            HeaderName::from_static("x-admin-key"),
        ]);

    let app = routes::router().layer(cors).with_state(state);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    println!("UtaNexa music API running on port {port}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

// Render and Docker stop containers with SIGTERM.
async fn shutdown() {
    use tokio::signal::unix::{signal, SignalKind};
    let mut term = signal(SignalKind::terminate()).expect("signal handler");
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}
