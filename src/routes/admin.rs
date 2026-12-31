use super::{track_id, TrackId, TRACK_COLUMNS};
use crate::{
    auth::Admin,
    error::{ApiError, ApiResult},
    AppState,
};
use axum::{
    extract::{rejection::JsonRejection, Query, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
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
    /// Only used on update; false hides the track.
    is_active: Option<bool>,
}

const INVALID: ApiError = ApiError(StatusCode::BAD_REQUEST, "Invalid track data");

pub async fn add(
    _admin: Admin,
    State(state): State<AppState>,
    body: Result<Json<NewTrack>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let Json(t) = body.map_err(|_| INVALID)?;

    check(&t)?;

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
    .map_err(write_error)?;

    state.trending_cache.write().await.clear();

    Ok((
        StatusCode::CREATED,
        Json(json!({ "success": true, "id": id })),
    ))
}

#[derive(Deserialize)]
pub struct RemoveParams {
    #[serde(default)]
    permanent: bool,
}

// Hides the track, or with ?permanent=true deletes it along with its history.
pub async fn remove(
    _admin: Admin,
    State(state): State<AppState>,
    path: TrackId,
    Query(params): Query<RemoveParams>,
) -> ApiResult<Json<Value>> {
    let sql = if params.permanent {
        "DELETE FROM music_tracks WHERE id=$1"
    } else {
        "UPDATE music_tracks SET is_active=FALSE WHERE id=$1"
    };
    let result = sqlx::query(sql)
        .bind(track_id(path)?)
        .execute(&state.db)
        .await?;

    if result.rows_affected() == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "Track not found"));
    }

    state.trending_cache.write().await.clear();

    Ok(Json(json!({ "success": true })))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct AdminTrack {
    id: i64,
    title: String,
    artist: String,
    language: String,
    genre: String,
    audio_url: String,
    cover_url: String,
    duration_seconds: i32,
    license: String,
    is_active: bool,
}

// Every track, including hidden ones.
pub async fn list(_admin: Admin, State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let tracks: Vec<AdminTrack> = sqlx::query_as(&format!(
        "SELECT {TRACK_COLUMNS}, t.license, t.is_active FROM music_tracks t \
         ORDER BY t.created_at DESC, t.id DESC"
    ))
    .fetch_all(&state.db)
    .await?;

    Ok(Json(json!({ "success": true, "tracks": tracks })))
}

pub async fn update(
    _admin: Admin,
    State(state): State<AppState>,
    path: TrackId,
    body: Result<Json<NewTrack>, JsonRejection>,
) -> ApiResult<Json<Value>> {
    let id = track_id(path)?;
    let Json(t) = body.map_err(|_| INVALID)?;
    check(&t)?;

    let result = sqlx::query(
        "UPDATE music_tracks SET title=$1, artist=$2, language=$3, genre=$4, audio_url=$5, \
         cover_url=$6, duration_seconds=$7, license=$8, is_active=COALESCE($9, is_active) \
         WHERE id=$10",
    )
    .bind(t.title.trim())
    .bind(t.artist.trim())
    .bind(&t.language)
    .bind(t.genre.trim())
    .bind(&t.audio_url)
    .bind(&t.cover_url)
    .bind(t.duration_seconds)
    .bind(t.license.trim())
    .bind(t.is_active)
    .bind(id)
    .execute(&state.db)
    .await
    .map_err(write_error)?;

    if result.rows_affected() == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "Track not found"));
    }

    state.trending_cache.write().await.clear();

    Ok(Json(json!({ "success": true })))
}

fn check(t: &NewTrack) -> ApiResult<()> {
    let blank = [&t.title, &t.artist, &t.license]
        .iter()
        .any(|v| v.trim().is_empty());
    if blank || !t.audio_url.starts_with("https://") || t.duration_seconds <= 0 {
        return Err(INVALID);
    }
    Ok(())
}

fn write_error(error: sqlx::Error) -> ApiError {
    match error.as_database_error() {
        Some(db) if db.is_unique_violation() => ApiError(
            StatusCode::CONFLICT,
            "This audio_url is already in the library",
        ),
        Some(db) if db.is_foreign_key_violation() => {
            ApiError(StatusCode::BAD_REQUEST, "Unknown language")
        }
        _ => error.into(),
    }
}
