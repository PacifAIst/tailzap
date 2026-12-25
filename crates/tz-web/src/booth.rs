// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The sound booth: gives the microphone another voice. See `tz-voice`.

use std::cell::RefCell;

use js_sys::{Array, Object, Reflect};
use tz_wire::voice::Voice;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    AudioContext, AudioContextState, AudioNode, AudioWorkletNode, AudioWorkletNodeOptions,
    MediaStream, MediaStreamAudioDestinationNode, MediaStreamTrack, Response,
};

use crate::dom::{Result, wait, window};

pub struct Booth {
    context: AudioContext,
    /// The program that changes voices.
    program: JsValue,
    out: MediaStreamAudioDestinationNode,
    /// From the microphone to the way out.
    line: RefCell<Vec<AudioNode>>,
}

impl Booth {
    /// Loads everything.
    pub async fn open() -> Result<Self> {
        let context = AudioContext::new()?;
        wait(context.audio_worklet()?.add_module("voice.js")?).await?;
        let answer: Response = wait(window().fetch_with_str("tz_voice_bg.wasm"))
            .await?
            .unchecked_into();
        if !answer.ok() {
            return Err("the voices did not load".into());
        }
        Ok(Self {
            program: wait(answer.array_buffer()?).await?,
            out: context.create_media_stream_destination()?,
            context,
            line: RefCell::default(),
        })
    }

    /// Speaks with another voice. Returns the sound that comes out.
    pub fn speak(&self, voice: Voice, microphone: &MediaStreamTrack) -> Result<MediaStreamTrack> {
        self.hush();
        let options = AudioWorkletNodeOptions::new();
        options.set_number_of_inputs(1);
        options.set_number_of_outputs(1);
        options.set_output_channel_count(&Array::of1(&1.into()));
        let own = Object::new();
        Reflect::set(&own, &"program".into(), &self.program)?;
        Reflect::set(&own, &"voice".into(), &(voice as u8).into())?;
        options.set_processor_options(Some(&own));
        let changer = AudioWorkletNode::new_with_options(&self.context, "tailzap-voice", &options)?;
        // One mouth, one channel.
        changer.set_channel_count(1);
        changer.set_channel_count_mode(web_sys::ChannelCountMode::Explicit);

        let stream = MediaStream::new()?;
        stream.add_track(microphone);
        let source = self.context.create_media_stream_source(&stream)?;
        source.connect_with_audio_node(&changer)?;
        changer.connect_with_audio_node(&self.out)?;
        *self.line.borrow_mut() = vec![source.into(), changer.into()];
        self.wake();
        self.out.stream().get_audio_tracks().get(0).dyn_into()
    }

    /// Whether sound comes out. Phones stop it for a call or another app.
    pub fn is_awake(&self) -> bool {
        self.context.state() == AudioContextState::Running
    }

    pub fn wake(&self) {
        let _ = self.context.resume();
    }

    /// Lets go of the microphone.
    pub fn rest(&self) {
        self.hush();
        let _ = self.context.suspend();
    }

    fn hush(&self) {
        for node in self.line.borrow_mut().drain(..) {
            let _ = node.disconnect();
        }
    }
}

impl Drop for Booth {
    fn drop(&mut self) {
        self.hush();
        let _ = self.context.close();
    }
}
