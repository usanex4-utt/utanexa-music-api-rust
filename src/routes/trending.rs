use super::{params, tracks_body, ListParams, Params, Track, TRACK_COLUMNS};
use crate::{
    auth::User,
    error::{ApiError, ApiResult},
    AppState,
};
use axum::{extract::State, http::StatusCode, Json};
use serde_json::Value;
use std::time::{Duration, Instant};

const CACHE_FOR: Duration = Duration::from_secs(60);
const TOP_N: i64 = 100;

pub type Cached = (Instant, Vec<Track>);

/// Score = sum of weights over the last 72 hours, halving every 24 hours.
/// play = 1, save = 3, use (in a Reel or Moment) = 5.
/// Tracks with no recent activity follow, newest first, so the list is never empty.
fn trending_sql() -> String {
    format!(
        "WITH signals AS (\
           SELECT track_id, CASE event_type WHEN 'use' THEN 5 ELSE 1 END AS weight, created_at \
           FROM music_events WHERE created_at > NOW() - INTERVAL '72 hours' \
           UNION ALL \
           SELECT track_id, 3, created_at FROM music_saves \
           WHERE created_at > NOW() - INTERVAL '72 hours'\
         ), scores AS (\
           SELECT track_id, \
             SUM(weight * POWER(0.5, EXTRACT(EPOCH FROM NOW() - created_at)::float8 / 86400)) AS score \
           FROM signals GROUP BY track_id\
         ) \
         SELECT {TRACK_COLUMNS} FROM music_tracks t \
         LEFT JOIN scores s ON s.track_id = t.id \
         WHERE t.is_active AND ($1::text IS NULL OR t.language = $1) \
         ORDER BY COALESCE(s.score, 0) DESC, t.created_at DESC, t.id DESC \
         LIMIT {TOP_N}"
    )
}

async fn top(state: &AppState, language: Option<&str>) -> ApiResult<Vec<Track>> {
    let key = language.unwrap_or("").to_owned();

    if let Some((at, tracks)) = state.trending_cache.read().await.get(&key) {
        if at.elapsed() < CACHE_FOR {
            return Ok(tracks.clone());
        }
    }

    // Only known languages reach the cache, so it cannot grow without limit.
    if let Some(code) = language {
        let known: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM music_languages WHERE code=$1)")
                .bind(code)
                .fetch_one(&state.db)
                .await?;
        if !known {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown language"));
        }
    }

    let tracks: Vec<Track> = sqlx::query_as(&trending_sql())
        .bind(language)
        .fetch_all(&state.db)
        .await?;

    state
        .trending_cache
        .write()
        .await
        .insert(key, (Instant::now(), tracks.clone()));

    Ok(tracks)
}

// GET /api/music/trending?language=hi&limit=20&offset=0
pub async fn trending(
    _user: User,
    State(state): State<AppState>,
    query: Params,
) -> ApiResult<Json<Value>> {
    let p: ListParams = params(query)?;
    let tracks = top(&state, p.language()).await?;

    let start = (p.offset() as usize).min(tracks.len());
    let end = (start + p.limit() as usize).min(tracks.len());

    Ok(tracks_body(&tracks[start..end]))
}
