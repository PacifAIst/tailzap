// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Camera and microphone.

use js_sys::JSON;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{MediaStream, MediaStreamConstraints, MediaStreamTrack};

use crate::dom::{Result, describe, wait, window};

const SOUND: &str =
    r#""audio":{"echoCancellation":true,"noiseSuppression":true,"autoGainControl":true}"#;

/// Why there is no picture or sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The person or the browser said no.
    Blocked,
    /// There is no camera or microphone.
    Missing,
    /// Another program is using them.
    Busy,
}

/// A picture from a camera. Switches the camera off when dropped.
pub struct Picture {
    pub track: MediaStreamTrack,
    /// Shows the person who holds the device, so the own preview is mirrored.
    pub front: bool,
}

/// Sound and picture of this side. Either can be missing.
pub struct Media {
    pub sound: Option<MediaStreamTrack>,
    /// The same sound with another voice.
    pub voiced: Option<MediaStreamTrack>,
    pub picture: Option<Picture>,
    /// The same picture with a hat on, or with something else behind the person.
    pub dressed: Option<MediaStreamTrack>,
}

impl Media {
    /// The sound that the other person hears.
    pub fn heard(&self) -> Option<&MediaStreamTrack> {
        self.voiced.as_ref().or(self.sound.as_ref())
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        self.track.stop();
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        if let Some(track) = &self.sound {
            track.stop();
        }
    }
}

/// Asks for both, and makes do with one if the device has only one. Without `picture`, the camera is
/// never even asked for.
pub async fn open(picture: bool) -> Result<Media, Problem> {
    if !picture {
        return Ok(sort(&ask(&format!("{{{SOUND}}}")).await?));
    }
    let mut problem = match ask(&format!("{{{SOUND},{}}}", camera(true))).await {
        Ok(stream) => return Ok(sort(&stream)),
        Err(Problem::Blocked) => return Err(Problem::Blocked),
        Err(problem) => problem,
    };
    for wish in [format!("{{{SOUND}}}"), format!("{{{}}}", camera(true))] {
        match ask(&wish).await {
            Ok(stream) => return Ok(sort(&stream)),
            Err(Problem::Missing) => {}
            Err(other) => problem = other,
        }
    }
    Err(problem)
}

/// Switches on one camera.
pub async fn picture(front: bool) -> Result<Picture, Problem> {
    let stream = ask(&format!("{{{}}}", camera(front))).await?;
    let track = first(&stream.get_video_tracks()).ok_or(Problem::Missing)?;
    Ok(Picture {
        track: smooth(track),
        front,
    })
}

fn camera(front: bool) -> String {
    let side = if front { "user" } else { "environment" };
    format!(
        r#""video":{{"facingMode":"{side}","width":{{"ideal":1280}},"height":{{"ideal":720}},"frameRate":{{"ideal":30}}}}"#
    )
}

async fn ask(wish: &str) -> Result<MediaStream, Problem> {
    let wish: MediaStreamConstraints = JSON::parse(wish)
        .map_err(|_| Problem::Missing)?
        .unchecked_into();
    let explain = |error: JsValue| match describe(&error).as_str() {
        "NotAllowedError" | "SecurityError" => Problem::Blocked,
        "NotFoundError" | "OverconstrainedError" => Problem::Missing,
        _ => Problem::Busy,
    };
    let devices = window()
        .navigator()
        .media_devices()
        .map_err(|_| Problem::Blocked)?;
    let stream = devices
        .get_user_media_with_constraints(&wish)
        .map_err(explain)?;
    wait(stream)
        .await
        .map(JsCast::unchecked_into)
        .map_err(explain)
}

fn sort(stream: &MediaStream) -> Media {
    let picture = first(&stream.get_video_tracks());
    Media {
        sound: first(&stream.get_audio_tracks()),
        picture: picture.map(|track| Picture {
            track: smooth(track),
            front: true,
        }),
        voiced: None,
        dressed: None,
    }
}

/// People move, so smooth movement matters more than sharp details.
fn smooth(track: MediaStreamTrack) -> MediaStreamTrack {
    let _ = js_sys::Reflect::set(&track, &"contentHint".into(), &"motion".into());
    track
}

fn first(tracks: &js_sys::Array) -> Option<MediaStreamTrack> {
    tracks.get(0).dyn_into().ok()
}
