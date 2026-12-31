# utanexa-music-api

Rust (axum + sqlx) server for the UtaNexa music library and trending list.

## Setup
1. Run `migrations/001_music.sql` once in the Supabase SQL editor.
2. Environment variables:
   - `DATABASE_URL` (required): the same database FastAPI uses. On Supabase use the **session pooler or direct URL (port 5432)**; the transaction pooler (6543) can fail with prepared statements.
   - `MUSIC_ADMIN_KEY`: secret for managing songs (use a long random value). Admin routes are disabled when it is not set.
   - `SUPABASE_URL` and `SUPABASE_SERVICE_KEY`: needed for audio upload and import. Create a public Storage bucket named `music`. Keep the service key on the server only.
   - `PORT` (default 10000)
3. Run `cargo run --release`, or deploy with Docker.

## Endpoints
Except for `/health` and the admin routes, send `Authorization: Bearer <session token>` (or the `usanex_session` cookie).

| Method | Path | Purpose |
| --- | --- | --- |
| GET | `/api/music/languages` | list languages |
| GET | `/api/music/trending?language=hi&limit=20&offset=0` | trending songs (omit language for all) |
| GET | `/api/music/tracks?language=&q=` | library and search |
| GET | `/api/music/tracks/{id}` | one song |
| POST | `/api/music/tracks/{id}/play` | record a play |
| POST | `/api/music/tracks/{id}/use` | record use in a Reel or Moment |
| PUT / DELETE | `/api/music/tracks/{id}/save` | save / unsave |
| GET | `/api/music/saved` | saved songs |

Admin routes need the `X-Admin-Key` header.

| Method | Path | Purpose |
| --- | --- | --- |
| GET | `/api/music/admin/tracks` | all songs, including hidden ones |
| POST | `/api/music/admin/tracks` | add a song |
| PUT | `/api/music/admin/tracks/{id}` | edit or restore a song |
| DELETE | `/api/music/admin/tracks/{id}` | hide a song; `?permanent=true` deletes it |
| POST | `/api/music/admin/upload` | save an audio file to storage |
| POST | `/api/music/admin/import` | copy a direct audio link to storage |

Upload and import accept MP3, M4A, AAC, WAV, OGG, Opus, FLAC and WebM, up to 25 MB.

Adding a song:

    curl -X POST $URL/api/music/admin/tracks \
      -H "X-Admin-Key: $MUSIC_ADMIN_KEY" -H "Content-Type: application/json" \
      -d '{"title":"...","artist":"...","language":"hi","audio_url":"https://...","duration_seconds":30,"license":"..."}'

## How trending works
Over the last 72 hours: play = 1, save = 3, use = 5. The weight halves every 24 hours. One user's play or use of one song counts once a day. Results are cached for 60 seconds, up to the top 100.

## Test
    cargo build --release && ./tests/smoke.sh   # needs local PostgreSQL 16
