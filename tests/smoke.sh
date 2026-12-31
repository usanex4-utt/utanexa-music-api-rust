#!/usr/bin/env bash
# End-to-end check against a throwaway local PostgreSQL. Run after `cargo build --release`.
set -euo pipefail
cd "$(dirname "$0")/.."
BIN=${PG_BIN:-/usr/lib/postgresql/16/bin}
DIR=$(mktemp -d)
AS=(); [ "$(id -u)" = 0 ] && { chown postgres "$DIR"; AS=(runuser -u postgres --); }
"${AS[@]}" "$BIN/initdb" -D "$DIR/data" -U postgres -A trust -E UTF8 >/dev/null
"${AS[@]}" "$BIN/pg_ctl" -D "$DIR/data" -l "$DIR/log" -o "-p 55432 -k $DIR" -w start >/dev/null
trap 'kill ${APP:-0} 2>/dev/null; "${AS[@]}" "$BIN/pg_ctl" -D "$DIR/data" -w stop >/dev/null; rm -rf "$DIR"' EXIT
SQL=(psql -h "$DIR" -p 55432 -U postgres -v ON_ERROR_STOP=1 -q)

# Minimal copy of the FastAPI tables this service depends on.
"${SQL[@]}" <<'SQL'
CREATE TABLE users (id SERIAL PRIMARY KEY);
CREATE TABLE user_sessions (session_token VARCHAR(128) UNIQUE, user_id INTEGER, is_active BOOLEAN, expires_at TIMESTAMPTZ);
INSERT INTO users VALUES (1),(2);
INSERT INTO user_sessions VALUES ('u1',1,true,NOW()+INTERVAL '1 day'),('u2',2,true,NOW()+INTERVAL '1 day'),('old',1,true,NOW()-INTERVAL '1 day');
SQL
"${SQL[@]}" -f migrations/001_music.sql

PORT=18080 DATABASE_URL="postgresql+psycopg://postgres@127.0.0.1:55432/postgres?sslmode=disable" \
  MUSIC_ADMIN_KEY=secret ./target/release/utanexa-music-api >/dev/null & APP=$!
for _ in $(seq 50); do curl -sf 127.0.0.1:18080/health >/dev/null && break; sleep 0.1; done

fail=0
check() { # name, expected substring, curl args...
  local name=$1 want=$2; shift 2
  local got; got=$(curl -s --noproxy 127.0.0.1 -w ' %{http_code}' "$@")
  if [[ $got == *"$want"* ]]; then echo "ok   $name"; else echo "FAIL $name: $got"; fail=1; fi
}
B=http://127.0.0.1:18080/api/music
U1=(-H 'Authorization: Bearer u1'); U2=(-H 'Cookie: a=b; usanex_session=u2')
ADMIN=(-H 'X-Admin-Key: secret' -H 'Content-Type: application/json')
track() { echo "{\"title\":\"$1\",\"artist\":\"A\",\"language\":\"$2\",\"audio_url\":\"https://x.test/$1.mp3\",\"duration_seconds\":30,\"license\":\"own\"}"; }

check "health" '"status":"ok"' http://127.0.0.1:18080/health
check "no login" ' 401' $B/trending
check "expired session" ' 401' -H 'Authorization: Bearer old' $B/trending
check "wrong admin key" ' 403' -H 'X-Admin-Key: nope' -H 'Content-Type: application/json' -d "$(track one hi)" $B/admin/tracks
check "add hindi 1" '"id":1' "${ADMIN[@]}" -d "$(track one hi)" $B/admin/tracks
check "add hindi 2" '"id":2' "${ADMIN[@]}" -d "$(track two hi)" $B/admin/tracks
check "add punjabi" '"id":3' "${ADMIN[@]}" -d "$(track three pa)" $B/admin/tracks
check "duplicate url" ' 409' "${ADMIN[@]}" -d "$(track one hi)" $B/admin/tracks
check "unknown language" ' 400' "${ADMIN[@]}" -d "$(track four zz)" $B/admin/tracks
check "bad body" ' 400' "${ADMIN[@]}" -d '{}' $B/admin/tracks
check "languages" '"native_name":"ਪੰਜਾਬੀ"' "${U1[@]}" $B/languages
check "play" '"recorded":true' "${U1[@]}" -X POST $B/tracks/1/play
check "replay not counted" '"recorded":false' "${U1[@]}" -X POST $B/tracks/1/play
check "use (cookie login)" '"recorded":true' "${U2[@]}" -X POST $B/tracks/1/use
check "play missing track" ' 404' "${U1[@]}" -X POST $B/tracks/99/play
check "bad id" 'Invalid track id' "${U1[@]}" -X POST $B/tracks/abc/play
# Track 1 (score ~6) must beat the newer track 2 (no activity).
check "trending order" '"tracks":[{"artist":"A","audio_url":"https://x.test/one.mp3"' "${U1[@]}" "$B/trending?language=hi"
check "language filter" '"title":"three"' "${U1[@]}" "$B/trending?language=pa"
check "trending bad language" ' 400' "${U1[@]}" "$B/trending?language=zz"
check "offset past end" '"tracks":[]' "${U1[@]}" "$B/trending?offset=500"
check "search" '"title":"two"' "${U1[@]}" "$B/tracks?q=TW"
check "search wildcard is literal" '"tracks":[]' "${U1[@]}" "$B/tracks?q=%25"
check "save" '"saved":true' "${U1[@]}" -X PUT $B/tracks/2/save
check "saved list" '"title":"two"' "${U1[@]}" $B/saved
check "saved is per user" '"tracks":[]' "${U2[@]}" $B/saved
check "unsave" '"saved":false' "${U1[@]}" -X DELETE $B/tracks/2/save
check "admin remove" '"success":true' "${ADMIN[@]}" -X DELETE $B/admin/tracks/1
check "removed is hidden" ' 404' "${U1[@]}" $B/tracks/1
check "admin list includes hidden" '"is_active":false' -H 'X-Admin-Key: secret' $B/admin/tracks
check "admin list needs key" ' 403' $B/admin/tracks
check "admin update and restore" '"success":true' "${ADMIN[@]}" -X PUT -d "$(track one hi | sed 's/}$/,"is_active":true}/')" $B/admin/tracks/1
check "restored is visible" '"title":"one"' "${U1[@]}" $B/tracks/1
check "update duplicate url" ' 409' "${ADMIN[@]}" -X PUT -d "$(track two hi)" $B/admin/tracks/1
check "update missing" ' 404' "${ADMIN[@]}" -X PUT -d "$(track nine hi)" $B/admin/tracks/99
check "permanent delete" '"success":true' "${ADMIN[@]}" -X DELETE "$B/admin/tracks/1?permanent=true"
check "permanently gone" ' 404' "${ADMIN[@]}" -X DELETE "$B/admin/tracks/1?permanent=true"
check "url can be reused" '"success":true' "${ADMIN[@]}" -d "$(track one hi)" $B/admin/tracks
check "upload needs key" ' 403' --data-binary 'ID3x' $B/admin/upload
check "upload rejects non-audio" ' 415' -H 'X-Admin-Key: secret' --data-binary '<html>' $B/admin/upload
check "import blocks local address" ' 400' "${ADMIN[@]}" -d '{"url":"https://127.0.0.1/a.mp3"}' $B/admin/import
check "import needs https" ' 400' "${ADMIN[@]}" -d '{"url":"http://example.com/a.mp3"}' $B/admin/import
check "upload needs storage config" ' 503' -H 'X-Admin-Key: secret' --data-binary 'ID3xxxx' $B/admin/upload
exit $fail
