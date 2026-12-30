-- Run once in the Supabase SQL editor before deploying the music API.

CREATE TABLE IF NOT EXISTS public.music_languages (
    code VARCHAR(8) PRIMARY KEY,
    name VARCHAR(40) NOT NULL,
    native_name VARCHAR(40) NOT NULL,
    sort_order SMALLINT NOT NULL DEFAULT 100
);

INSERT INTO public.music_languages (code, name, native_name, sort_order) VALUES
    ('hi', 'Hindi', 'हिन्दी', 1),
    ('en', 'English', 'English', 2),
    ('pa', 'Punjabi', 'ਪੰਜਾਬੀ', 3),
    ('bho', 'Bhojpuri', 'भोजपुरी', 4),
    ('ta', 'Tamil', 'தமிழ்', 5),
    ('te', 'Telugu', 'తెలుగు', 6),
    ('bn', 'Bengali', 'বাংলা', 7),
    ('mr', 'Marathi', 'मराठी', 8),
    ('gu', 'Gujarati', 'ગુજરાતી', 9),
    ('kn', 'Kannada', 'ಕನ್ನಡ', 10),
    ('ml', 'Malayalam', 'മലയാളം', 11),
    ('ur', 'Urdu', 'اردو', 12)
ON CONFLICT (code) DO NOTHING;

CREATE TABLE IF NOT EXISTS public.music_tracks (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(200) NOT NULL,
    artist VARCHAR(200) NOT NULL,
    language VARCHAR(8) NOT NULL REFERENCES public.music_languages(code),
    genre VARCHAR(60) NOT NULL DEFAULT '',
    audio_url TEXT NOT NULL UNIQUE,
    cover_url TEXT NOT NULL DEFAULT '',
    duration_seconds INTEGER NOT NULL CHECK (duration_seconds > 0),
    license TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS ix_music_tracks_language
    ON public.music_tracks(language, created_at DESC) WHERE is_active;

CREATE TABLE IF NOT EXISTS public.music_events (
    id BIGSERIAL PRIMARY KEY,
    track_id BIGINT NOT NULL REFERENCES public.music_tracks(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES public.users(id) ON DELETE CASCADE,
    event_type VARCHAR(8) NOT NULL CHECK (event_type IN ('play', 'use')),
    event_date DATE NOT NULL DEFAULT CURRENT_DATE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (track_id, user_id, event_type, event_date)
);
CREATE INDEX IF NOT EXISTS ix_music_events_recent ON public.music_events(created_at, track_id);

CREATE TABLE IF NOT EXISTS public.music_saves (
    track_id BIGINT NOT NULL REFERENCES public.music_tracks(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES public.users(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (track_id, user_id)
);
CREATE INDEX IF NOT EXISTS ix_music_saves_user ON public.music_saves(user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS ix_music_saves_recent ON public.music_saves(created_at, track_id);

-- Only the API (direct database connection) should read or write these tables.
ALTER TABLE public.music_languages ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.music_tracks ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.music_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.music_saves ENABLE ROW LEVEL SECURITY;
