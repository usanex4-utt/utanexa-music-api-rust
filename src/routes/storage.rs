//! Copies licensed audio into the public Supabase Storage bucket `music`,
//! either from an uploaded file or from a direct link to an audio file.

use crate::{
    auth::Admin,
    error::{ApiError, ApiResult},
    AppState,
};
use axum::{body::Bytes, extract::State, http::StatusCode, Json};
use reqwest::{redirect::Policy, Client, Url};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    env,
    net::{IpAddr, SocketAddr},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const MAX_BYTES: usize = 25 * 1024 * 1024;
const TOO_BIG: ApiError = ApiError(StatusCode::PAYLOAD_TOO_LARGE, "Audio must be 25 MB or smaller");
const BAD_LINK: ApiError = ApiError(StatusCode::BAD_REQUEST, "This link cannot be imported");

/// (extension, content type) judged from the file's first bytes, never from its name.
fn audio_type(data: &[u8]) -> Option<(&'static str, &'static str)> {
    match data {
        [b'I', b'D', b'3', ..] => Some(("mp3", "audio/mpeg")),
        [0xFF, b, ..] if b & 0xF6 == 0xF0 => Some(("aac", "audio/aac")),
        [0xFF, b, ..] if b & 0xE0 == 0xE0 && b & 0x06 != 0 => Some(("mp3", "audio/mpeg")),
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => Some(("m4a", "audio/mp4")),
        [b'O', b'g', b'g', b'S', ..] => Some(("ogg", "audio/ogg")),
        [b'f', b'L', b'a', b'C', ..] => Some(("flac", "audio/flac")),
        [0x1A, 0x45, 0xDF, 0xA3, ..] => Some(("webm", "audio/webm")),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..] => Some(("wav", "audio/wav")),
        _ => None,
    }
}

// The server must not be usable to read its own private network.
fn is_public(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_multicast()
                || a == 0
                || a >= 240
                || (a == 100 && (64..128).contains(&b)))
        }
        // Only global unicast (2000::/3).
        IpAddr::V6(v6) => v6.segments()[0] & 0xE000 == 0x2000,
    }
}

async fn download(link: &str) -> ApiResult<Vec<u8>> {
    let mut url = Url::parse(link).map_err(|_| BAD_LINK)?;

    for _ in 0..5 {
        if url.scheme() != "https" {
            return Err(BAD_LINK);
        }
        let host = url.host_str().ok_or(BAD_LINK)?.to_owned();
        let port = url.port_or_known_default().unwrap_or(443);
        let addresses: Vec<SocketAddr> = tokio::net::lookup_host((host.trim_matches(['[', ']']), port))
            .await
            .map_err(|_| BAD_LINK)?
            .collect();
        if addresses.is_empty() || addresses.iter().any(|a| !is_public(a.ip())) {
            return Err(BAD_LINK);
        }

        // Connect only to the addresses just checked, and check every redirect again.
        let client = Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .resolve_to_addrs(&host, &addresses)
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|_| BAD_LINK)?;
        let mut response = client.get(url.clone()).send().await.map_err(|_| BAD_LINK)?;

        if response.status().is_redirection() {
            let next = response.headers().get("location").and_then(|v| v.to_str().ok());
            url = next.and_then(|n| url.join(n).ok()).ok_or(BAD_LINK)?;
            continue;
        }
        if !response.status().is_success() {
            return Err(BAD_LINK);
        }

        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| BAD_LINK)? {
            if data.len() + chunk.len() > MAX_BYTES {
                return Err(TOO_BIG);
            }
            data.extend_from_slice(&chunk);
        }
        return Ok(data);
    }

    Err(BAD_LINK)
}

async fn store(data: Vec<u8>) -> ApiResult<Json<Value>> {
    let (Some((extension, content_type)), false) = (audio_type(&data), data.is_empty()) else {
        return Err(ApiError(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "This is not an audio file (MP3, M4A, AAC, WAV, OGG, Opus, FLAC or WebM)",
        ));
    };

    let (Ok(base), Ok(key)) = (env::var("SUPABASE_URL"), env::var("SUPABASE_SERVICE_KEY")) else {
        return Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, "Storage is not configured"));
    };
    let base = base.trim_end_matches('/');
    let name = format!(
        "{}.{extension}",
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos()
    );

    let sent = Client::new()
        .post(format!("{base}/storage/v1/object/music/{name}"))
        .bearer_auth(&key)
        .header("apikey", &key)
        .header("content-type", content_type)
        .timeout(Duration::from_secs(60))
        .body(data)
        .send()
        .await;

    match sent {
        Ok(response) if response.status().is_success() => Ok(Json(json!({
            "success": true,
            "url": format!("{base}/storage/v1/object/public/music/{name}"),
        }))),
        other => {
            match other {
                Ok(response) => eprintln!("Storage upload failed: {}", response.status()),
                Err(error) => eprintln!("Storage upload failed: {error}"),
            }
            Err(ApiError(StatusCode::BAD_GATEWAY, "Could not save to storage"))
        }
    }
}

// POST /api/music/admin/upload with the file as the raw body.
pub async fn upload(_admin: Admin, State(_state): State<AppState>, body: Bytes) -> ApiResult<Json<Value>> {
    store(body.into()).await
}

#[derive(Deserialize)]
pub struct Import {
    url: String,
}

pub async fn import(_admin: Admin, Json(request): Json<Import>) -> ApiResult<Json<Value>> {
    store(download(&request.url).await?).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_addresses_are_blocked() {
        for ip in ["127.0.0.1", "10.0.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1", "::1", "fd00::1", "::ffff:127.0.0.1"] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        assert!(is_public("8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn only_audio_is_accepted() {
        assert_eq!(audio_type(b"ID3\x04rest").unwrap().0, "mp3");
        assert_eq!(audio_type(&[0xFF, 0xFB, 0x90]).unwrap().0, "mp3");
        assert_eq!(audio_type(&[0xFF, 0xF1, 0x50]).unwrap().0, "aac");
        assert_eq!(audio_type(b"fLaC\0").unwrap().0, "flac");
        assert_eq!(audio_type(&[0x1A, 0x45, 0xDF, 0xA3]).unwrap().0, "webm");
        assert!(audio_type(b"<!DOCTYPE html>").is_none());
    }
}
