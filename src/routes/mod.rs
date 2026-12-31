mod admin;
mod library;
mod storage;
pub mod trending;

use crate::{
    error::{ApiError, ApiResult},
    AppState,
};
use axum::{
    extract::{DefaultBodyLimit, rejection::PathRejection, rejection::QueryRejection, Path, Query},
    http::StatusCode,
    routing::{get, post, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const TRACK_COLUMNS: &str = "t.id, t.title, t.artist, t.language, t.genre, \
     t.audio_url, t.cover_url, t.duration_seconds";

#[derive(Clone, Serialize, sqlx::FromRow)]
pub struct Track {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub language: String,
    pub genre: String,
    pub audio_url: String,
    pub cover_url: String,
    pub duration_seconds: i32,
}

#[derive(Deserialize)]
pub struct ListParams {
    pub language: Option<String>,
    pub q: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

impl ListParams {
    pub fn limit(&self) -> i64 {
        self.limit.unwrap_or(20).clamp(1, 50)
    }

    pub fn offset(&self) -> i64 {
        self.offset.unwrap_or(0).max(0)
    }

    pub fn language(&self) -> Option<&str> {
        self.language
            .as_deref()
            .filter(|l| !l.is_empty() && *l != "all")
    }
}

pub type Params = Result<Query<ListParams>, QueryRejection>;
pub type TrackId = Result<Path<i64>, PathRejection>;

pub fn params(query: Params) -> ApiResult<ListParams> {
    query
        .map(|Query(p)| p)
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid query parameters"))
}

pub fn track_id(path: TrackId) -> ApiResult<i64> {
    path.map(|Path(id)| id)
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid track id"))
}

pub fn tracks_body(tracks: &[Track]) -> Json<Value> {
    Json(json!({ "success": true, "tracks": tracks }))
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "service": "utanexa-music-api" }))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route("/api/music/languages", get(library::languages))
        .route("/api/music/trending", get(trending::trending))
        .route("/api/music/tracks", get(library::list))
        .route("/api/music/saved", get(library::saved))
        .route("/api/music/tracks/{id}", get(library::one))
        .route("/api/music/tracks/{id}/play", post(library::play))
        .route("/api/music/tracks/{id}/use", post(library::used))
        .route(
            "/api/music/tracks/{id}/save",
            put(library::save).delete(library::unsave),
        )
        .route("/api/music/admin/import", post(storage::import))
        .route(
            "/api/music/admin/upload",
            post(storage::upload).layer(DefaultBodyLimit::max(storage::MAX_BYTES)),
        )
        .route("/api/music/admin/tracks", get(admin::list).post(admin::add))
        .route("/api/music/admin/tracks/{id}", put(admin::update).delete(admin::remove))
}
