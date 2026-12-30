use super::{params, track_id, tracks_body, Params, Track, TrackId, TRACK_COLUMNS};
use crate::{
    auth::User,
    error::{ApiError, ApiResult},
    AppState,
};
use axum::{extract::State, http::StatusCode, Json};
use serde::Serialize;
use serde_json::{json, Value};

const NOT_FOUND: ApiError = ApiError(StatusCode::NOT_FOUND, "Track not found");

#[derive(Serialize, sqlx::FromRow)]
pub struct Language {
    code: String,
    name: String,
    native_name: String,
}

pub async fn languages(_user: User, State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let rows: Vec<Language> = sqlx::query_as(
        "SELECT code, name, native_name FROM music_languages ORDER BY sort_order, code",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(json!({ "success": true, "languages": rows })))
}

// GET /api/music/tracks?language=pa&q=text
pub async fn list(
    _user: User,
    State(state): State<AppState>,
    query: Params,
) -> ApiResult<Json<Value>> {
    let p = params(query)?;

    // STRPOS treats the search text literally, so % and _ are not wildcards.
    let tracks: Vec<Track> = sqlx::query_as(&format!(
        "SELECT {TRACK_COLUMNS} FROM music_tracks t \
         WHERE t.is_active AND ($1::text IS NULL OR t.language = $1) \
           AND ($2::text = '' OR STRPOS(LOWER(t.title), LOWER($2)) > 0 \
                             OR STRPOS(LOWER(t.artist), LOWER($2)) > 0) \
         ORDER BY t.created_at DESC, t.id DESC LIMIT $3 OFFSET $4"
    ))
    .bind(p.language())
    .bind(p.q.as_deref().unwrap_or("").trim())
    .bind(p.limit())
    .bind(p.offset())
    .fetch_all(&state.db)
    .await?;

    Ok(tracks_body(&tracks))
}

pub async fn saved(
    User(user): User,
    State(state): State<AppState>,
    query: Params,
) -> ApiResult<Json<Value>> {
    let p = params(query)?;

    let tracks: Vec<Track> = sqlx::query_as(&format!(
        "SELECT {TRACK_COLUMNS} FROM music_saves s JOIN music_tracks t ON t.id = s.track_id \
         WHERE s.user_id = $1 AND t.is_active \
         ORDER BY s.created_at DESC, t.id DESC LIMIT $2 OFFSET $3"
    ))
    .bind(user)
    .bind(p.limit())
    .bind(p.offset())
    .fetch_all(&state.db)
    .await?;

    Ok(tracks_body(&tracks))
}

async fn find(state: &AppState, id: i64) -> ApiResult<Track> {
    sqlx::query_as(&format!(
        "SELECT {TRACK_COLUMNS} FROM music_tracks t WHERE t.id = $1 AND t.is_active"
    ))
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(NOT_FOUND)
}

pub async fn one(
    _user: User,
    State(state): State<AppState>,
    path: TrackId,
) -> ApiResult<Json<Value>> {
    let track = find(&state, track_id(path)?).await?;
    Ok(Json(json!({ "success": true, "track": track })))
}

// One counted event per user, track, type and day, so replays cannot inflate trending.
async fn record(state: &AppState, path: TrackId, user: i32, kind: &str) -> ApiResult<Json<Value>> {
    let id = find(state, track_id(path)?).await?.id;

    let result = sqlx::query(
        "INSERT INTO music_events (track_id, user_id, event_type) VALUES ($1, $2, $3) \
         ON CONFLICT (track_id, user_id, event_type, event_date) DO NOTHING",
    )
    .bind(id)
    .bind(user)
    .bind(kind)
    .execute(&state.db)
    .await?;

    Ok(Json(
        json!({ "success": true, "recorded": result.rows_affected() > 0 }),
    ))
}

pub async fn play(
    User(user): User,
    State(state): State<AppState>,
    path: TrackId,
) -> ApiResult<Json<Value>> {
    record(&state, path, user, "play").await
}

pub async fn used(
    User(user): User,
    State(state): State<AppState>,
    path: TrackId,
) -> ApiResult<Json<Value>> {
    record(&state, path, user, "use").await
}

pub async fn save(
    User(user): User,
    State(state): State<AppState>,
    path: TrackId,
) -> ApiResult<Json<Value>> {
    let id = find(&state, track_id(path)?).await?.id;

    sqlx::query(
        "INSERT INTO music_saves (track_id, user_id) VALUES ($1, $2) \
         ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(user)
    .execute(&state.db)
    .await?;

    Ok(Json(json!({ "success": true, "saved": true })))
}

pub async fn unsave(
    User(user): User,
    State(state): State<AppState>,
    path: TrackId,
) -> ApiResult<Json<Value>> {
    sqlx::query("DELETE FROM music_saves WHERE track_id=$1 AND user_id=$2")
        .bind(track_id(path)?)
        .bind(user)
        .execute(&state.db)
        .await?;

    Ok(Json(json!({ "success": true, "saved": false })))
}
