# utanexa-music-api

UtaNexa ki music library aur trending ke liye Rust (axum + sqlx) server.

## Setup
1. `migrations/001_music.sql` ko Supabase SQL editor me ek baar chalayein.
2. Environment:
   - `DATABASE_URL` (required): wahi database jo FastAPI use karta hai. Supabase me **session pooler / direct (port 5432)** wala URL lein; transaction pooler (6543) prepared statements ke saath fail ho sakta hai.
   - `MUSIC_ADMIN_KEY`: gaane add/remove karne ka secret (lamba random rakhein). Set na ho to admin routes band.
   - `PORT` (default 10000)
3. `cargo run --release` ya Docker se deploy.

## Endpoints
`/health` ke alawa user routes me `Authorization: Bearer <session token>` (ya `usanex_session` cookie) chahiye.

| Method | Path | Kaam |
| --- | --- | --- |
| GET | `/api/music/languages` | bhashaon ki list |
| GET | `/api/music/trending?language=hi&limit=20&offset=0` | trending (language na dein to sab) |
| GET | `/api/music/tracks?language=&q=` | library aur search |
| GET | `/api/music/tracks/{id}` | ek gaana |
| POST | `/api/music/tracks/{id}/play` | play record |
| POST | `/api/music/tracks/{id}/use` | Reel/Moment me use record |
| PUT / DELETE | `/api/music/tracks/{id}/save` | save / unsave |
| GET | `/api/music/saved` | saved gaane |
| GET | `/api/music/admin/tracks` | saare gaane, hidden bhi (`X-Admin-Key`) |
| PUT | `/api/music/admin/tracks/{id}` | gaana edit / restore (`X-Admin-Key`) |
| POST | `/api/music/admin/tracks` | gaana add (`X-Admin-Key`) |
| DELETE | `/api/music/admin/tracks/{id}` | gaana hide; `?permanent=true` se hamesha ke liye delete (`X-Admin-Key`) |

Gaana add karna:

    curl -X POST $URL/api/music/admin/tracks \
      -H "X-Admin-Key: $MUSIC_ADMIN_KEY" -H "Content-Type: application/json" \
      -d '{"title":"...","artist":"...","language":"hi","audio_url":"https://...","duration_seconds":30,"license":"..."}'

## Trending kaise banta hai
Pichhle 72 ghante: play = 1, save = 3, use = 5. Har 24 ghante me weight aadha. Ek user ka ek gaane par play/use din me ek hi baar ginta hai. Result 60 second cache hota hai, aur top 100 tak milta hai.

## Test
    cargo build --release && ./tests/smoke.sh   # local PostgreSQL 16 chahiye
