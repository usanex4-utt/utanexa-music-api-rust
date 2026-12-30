use super::{track_id, TrackId};
use crate::{
    auth::Admin,
    error::{ApiError, ApiResult},
    AppState,
};
use axum::{
    extract::{rejection::JsonRejection, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct NewTrack {
    title: String,
    artist: String,
    language: String,
    #[serde(default)]
    genre: String,
    audio_url: String,
    #[serde(default)]
    cover_url: String,
    duration_seconds: i32,
    /// Where the right to use this audio comes from.
    license: String,
}

const INVALID: ApiError = ApiError(StatusCode::BAD_REQUEST, "Invalid track data");

pub async fn add(
    _admin: Admin,
    State(state): State<AppState>,
    body: Result<Json<NewTrack>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let Json(t) = body.map_err(|_| INVALID)?;

    let blank = [&t.title, &t.artist, &t.license]
        .iter()
        .any(|v| v.trim().is_empty());
    if blank || !t.audio_url.starts_with("https://") || t.duration_seconds <= 0 {
        return Err(INVALID);
    }

    let id: i64 = sqlx::query_scalar(
        "INSERT INTO music_tracks \
         (title, artist, language, genre, audio_url, cover_url, duration_seconds, license) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
    )
    .bind(t.title.trim())
    .bind(t.artist.trim())
    .bind(&t.language)
    .bind(t.genre.trim())
    .bind(&t.audio_url)
    .bind(&t.cover_url)
    .bind(t.duration_seconds)
    .bind(t.license.trim())
    .fetch_one(&state.db)
    .await
    .map_err(|error| match error.as_database_error() {
        Some(db) if db.is_unique_violation() => ApiError(
            StatusCode::CONFLICT,
            "This audio_url is already in the library",
        ),
        Some(db) if db.is_foreign_key_violation() => {
            ApiError(StatusCode::BAD_REQUEST, "Unknown language")
        }
        _ => error.into(),
    })?;

    state.trending_cache.write().await.clear();

    Ok((
        StatusCode::CREATED,
        Json(json!({ "success": true, "id": id })),
    ))
}

// Hides the track; history is kept.
pub async fn remove(
    _admin: Admin,
    State(state): State<AppState>,
    path: TrackId,
) -> ApiResult<Json<Value>> {
    let result = sqlx::query("UPDATE music_tracks SET is_active=FALSE WHERE id=$1")
        .bind(track_id(path)?)
        .execute(&state.db)
        .await?;

    if result.rows_affected() == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "Track not found"));
    }

    state.trending_cache.write().await.clear();

    Ok(Json(json!({ "success": true })))
}
