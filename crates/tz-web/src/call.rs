//! The direct connection between the two browsers.

use js_sys::{Array, ArrayBuffer, Function, Map, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;
use web_sys::{
    MediaStream, MediaStreamTrack, MessageEvent, RtcBundlePolicy, RtcConfiguration, RtcDataChannel,
    RtcDataChannelInit, RtcDataChannelState, RtcDataChannelType, RtcIceCandidateInit,
    RtcIceTransportPolicy, RtcOfferOptions, RtcPeerConnection, RtcPeerConnectionIceEvent,
    RtcPeerConnectionState, RtcRtpReceiver, RtcRtpSender, RtcRtpTransceiver,
    RtcRtpTransceiverDirection, RtcRtpTransceiverInit, RtcSdpType, RtcSessionDescriptionInit,
    RtcSignalingState, RtcTrackEvent,
};

use crate::dom::{Listener, Result, now, wait};
use crate::event::{Event, Events};
use crate::keys::Keys;
use crate::media::Media;
use crate::settings::Settings;

pub enum News {
    /// One more address where this browser can be reached.
    Address(String),
    /// The connection was made or lost.
    State(RtcPeerConnectionState),
    /// The channel for messages is open.
    Open,
    /// A message from the channel. Still sealed.
    Message(Vec<u8>),
    /// The other side has closed the connection.
    Closed,
}

/// How the call travels.
pub struct Route {
    pub relayed: bool,
    /// The version of the browser's own encryption underneath ours.
    pub dtls: &'static str,
    /// The size of the picture that this side sends, and how many leave per second.
    pub sent: Option<[f64; 3]>,
}

/// The connection of one call. Closes when dropped.
pub struct Call {
    /// Whether this side makes the offers.
    pub first: bool,
    /// The number of the last offer.
    pub number: u32,
    /// The other person's sound and picture.
    pub theirs: MediaStream,
    connection: RtcPeerConnection,
    channel: RtcDataChannel,
    picture: Option<RtcRtpSender>,
    /// How many bytes have arrived, and when the last ones did.
    received: f64,
    heard: f64,
    listeners: Vec<Listener>,
}

impl Call {
    /// Prepares a connection. `number` comes back with every piece of news.
    pub fn new(events: &Events, number: u32, first: bool, settings: &Settings) -> Result<Self> {
        let config = RtcConfiguration::new();
        config.set_ice_servers(&settings.servers(false));
        if settings.relay {
            config.set_ice_transport_policy(RtcIceTransportPolicy::Relay);
        }
        // One port for everything. That connects faster, and routers have less to get wrong.
        config.set_bundle_policy(RtcBundlePolicy::MaxBundle);
        let connection = RtcPeerConnection::new_with_configuration(&config)?;
        // Both sides open the same channel, so nobody has to announce it.
        let init = RtcDataChannelInit::new();
        init.set_negotiated(true);
        init.set_id(0);
        let channel = connection.create_data_channel_with_data_channel_dict("tailzap", &init);
        channel.set_binary_type(RtcDataChannelType::Arraybuffer);
        let theirs = MediaStream::new()?;
        let listeners = listen(events, number, &connection, &channel, &theirs);
        Ok(Self {
            first,
            number: 0,
            theirs,
            connection,
            channel,
            picture: None,
            received: 0.0,
            heard: now(),
            listeners,
        })
    }

    /// First side: offers a connection. Returns the details for the other browser.
    pub async fn offer(&mut self, keys: &Keys, media: &Media) -> Result<String> {
        for kind in ["audio", "video"] {
            let init = RtcRtpTransceiverInit::new();
            init.set_direction(RtcRtpTransceiverDirection::Sendrecv);
            let line = self
                .connection
                .add_transceiver_with_str_and_init(kind, &init);
            self.fill(&line, keys, media).await?;
        }
        self.describe(&RtcOfferOptions::new()).await
    }

    /// Second side: takes an offer. Returns the details for the other browser.
    pub async fn answer(&mut self, offer: &str, keys: &Keys, media: &Media) -> Result<String> {
        self.accept(RtcSdpType::Offer, offer).await?;
        if self.picture.is_none() {
            for line in self.connection.get_transceivers() {
                let line: RtcRtpTransceiver = line.unchecked_into();
                line.set_direction(RtcRtpTransceiverDirection::Sendrecv);
                self.fill(&line, keys, media).await?;
            }
        }
        let answer = wait(self.connection.create_answer()).await?;
        self.keep(&answer.unchecked_into()).await
    }

    /// Takes the other browser's details.
    pub async fn accept(&self, kind: RtcSdpType, details: &str) -> Result {
        let description = RtcSessionDescriptionInit::new(kind);
        description.set_sdp(details);
        wait(self.connection.set_remote_description(&description))
            .await
            .map(drop)
    }

    /// First side: looks for a new way after the connection was lost. Returns new details. An
    /// offer that the other side has not answered is taken back, because it may never arrive.
    pub async fn reroute(&mut self) -> Result<String> {
        if self.connection.signaling_state() == RtcSignalingState::HaveLocalOffer {
            let back = RtcSessionDescriptionInit::new(RtcSdpType::Rollback);
            wait(self.connection.set_local_description(&back)).await?;
        }
        self.number += 1;
        let options = RtcOfferOptions::new();
        options.set_ice_restart(true);
        self.describe(&options).await
    }

    async fn describe(&self, options: &RtcOfferOptions) -> Result<String> {
        let offer = wait(self.connection.create_offer_with_rtc_offer_options(options)).await?;
        self.keep(&offer.unchecked_into()).await
    }

    async fn keep(&self, own: &RtcSessionDescriptionInit) -> Result<String> {
        wait(self.connection.set_local_description(own)).await?;
        let details = self
            .connection
            .local_description()
            .ok_or("no connection details")?;
        Ok(details.sdp())
    }

    /// Puts sound or picture on one line of the call, through the encryption.
    async fn fill(&mut self, line: &RtcRtpTransceiver, keys: &Keys, media: &Media) -> Result {
        let (sender, receiver) = (line.sender(), line.receiver());
        let kind = receiver.track().kind();
        // First of all, so that no frame ever takes another way.
        sender.set_transform_opt_rtc_rtp_script_transform(Some(
            &keys.transform(&format!("{kind} out"))?,
        ));
        receiver.set_transform_opt_rtc_rtp_script_transform(Some(
            &keys.transform(&format!("{kind} in"))?,
        ));
        let track = if kind == "video" {
            prefer_formats(line);
            self.picture = Some(sender.clone());
            media.shown()
        } else {
            media.sound.as_ref()
        };
        // The browser keeps lips and voice together if both belong to one stream.
        if let Ok(set) = Reflect::get(&sender, &"setStreams".into())
            && let Some(set) = set.dyn_ref::<Function>()
        {
            OWN_STREAM.with(|stream| set.call1(&sender, stream))?;
        }
        wait(sender.replace_track(track)).await.map(drop)
    }

    /// Changes the picture that the other person sees.
    pub async fn show(&self, track: Option<&MediaStreamTrack>) {
        if let Some(sender) = &self.picture {
            let _ = wait(sender.replace_track(track)).await;
        }
    }

    /// One more address where the other browser can be reached.
    pub async fn add_address(&self, address: &str) {
        let Ok(address) = js_sys::JSON::parse(address) else {
            return;
        };
        let address: RtcIceCandidateInit = address.unchecked_into();
        let added = self
            .connection
            .add_ice_candidate_with_opt_rtc_ice_candidate_init(Some(&address));
        let _ = wait(added).await;
    }

    /// Sends a sealed message.
    pub fn send(&self, message: &[u8]) {
        if self.channel.ready_state() == RtcDataChannelState::Open {
            let _ = self.channel.send_with_u8_array(message);
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connection.connection_state() == RtcPeerConnectionState::Connected
    }

    /// For how long nothing at all has arrived, in milliseconds. Browsers send something every
    /// second or so, even if both people are quiet and in the dark.
    pub async fn silence(&mut self) -> f64 {
        let entries = self.stats().await.unwrap_or_default();
        let counts = entries.iter().filter_map(|entry| {
            let counts = matches!(
                text(entry, "type")?.as_str(),
                "transport" | "candidate-pair"
            );
            let count = Reflect::get(entry, &"bytesReceived".into())
                .ok()?
                .as_f64()?;
            counts.then_some(count)
        });
        let received: f64 = counts.sum();
        // It can go down too, when the browser forgets an old way.
        if received.total_cmp(&self.received).is_ne() {
            self.received = received;
            self.heard = now();
        }
        now() - self.heard
    }

    async fn stats(&self) -> Option<Vec<JsValue>> {
        let report: Map = wait(self.connection.get_stats())
            .await
            .ok()?
            .unchecked_into();
        report.values().into_iter().collect::<Result<_>>().ok()
    }

    /// Asks the browser how the call travels.
    pub async fn route(&self) -> Option<Route> {
        let entries = self.stats().await?;
        let find = |test: &dyn Fn(&JsValue) -> bool| entries.iter().find(|entry| test(entry));
        let transport = find(&|entry| text(entry, "type").as_deref() == Some("transport"))?;
        let pair = text(transport, "selectedCandidatePairId")?;
        let pair = find(&|entry| text(entry, "id").as_ref() == Some(&pair))?;
        let relayed = ["localCandidateId", "remoteCandidateId"]
            .iter()
            .any(|side| {
                let id = text(pair, side);
                let end = find(&|entry| id.is_some() && text(entry, "id") == id);
                end.and_then(|end| text(end, "candidateType")).as_deref() == Some("relay")
            });
        let dtls = match text(transport, "tlsVersion").as_deref() {
            Some("FEFC") => "DTLS 1.3",
            Some("FEFD") => "DTLS 1.2",
            _ => "DTLS",
        };
        let picture = find(&|entry| {
            text(entry, "type").as_deref() == Some("outbound-rtp")
                && text(entry, "kind").as_deref() == Some("video")
        });
        let number = |name: &str| Reflect::get(picture?, &name.into()).ok()?.as_f64();
        let sent = match ["frameWidth", "frameHeight", "framesPerSecond"].map(number) {
            [Some(wide), Some(high), Some(speed)] => Some([wide, high, speed]),
            _ => None,
        };
        Some(Route {
            relayed,
            dtls,
            sent,
        })
    }
}

/// One value of a report, if it is text.
fn text(entry: &JsValue, name: &str) -> Option<String> {
    Reflect::get(entry, &name.into()).ok()?.as_string()
}

impl Drop for Call {
    fn drop(&mut self) {
        self.listeners.clear();
        self.channel.close();
        self.connection.close();
    }
}

thread_local! {
    /// Only its name matters: both tracks of this side carry it.
    static OWN_STREAM: MediaStream = MediaStream::new().expect("browsers with video have streams");
}

fn listen(
    events: &Events,
    number: u32,
    connection: &RtcPeerConnection,
    channel: &RtcDataChannel,
    theirs: &MediaStream,
) -> Vec<Listener> {
    let tell = || {
        let events = events.clone();
        move |news| events.send(Event::Call(number, news))
    };
    let (address, state, open, message, closed) = (tell(), tell(), tell(), tell(), tell());
    // Streams have a function of their own called `clone`, which makes a new stream. Not this one.
    let (this, theirs) = (connection.clone(), Clone::clone(theirs));
    vec![
        Listener::new(connection, "icecandidate", move |event| {
            let found = event
                .unchecked_into::<RtcPeerConnectionIceEvent>()
                .candidate();
            if let Some(text) = found.and_then(|found| js_sys::JSON::stringify(&found).ok()) {
                address(News::Address(text.into()));
            }
        }),
        Listener::new(connection, "connectionstatechange", move |_| {
            state(News::State(this.connection_state()));
        }),
        Listener::new(connection, "track", move |event| {
            theirs.add_track(&event.unchecked_into::<RtcTrackEvent>().track());
        }),
        Listener::new(channel, "open", move |_| open(News::Open)),
        Listener::new(channel, "message", move |event| {
            let data = event.unchecked_into::<MessageEvent>().data();
            if let Ok(bytes) = data.dyn_into::<ArrayBuffer>() {
                message(News::Message(Uint8Array::new(&bytes).to_vec()));
            }
        }),
        Listener::new(channel, "close", move |_| closed(News::Closed)),
    ]
}

/// VP9 first, because every byte of it can be encrypted. VP8 if one side doesn't know VP9. Other
/// formats would break when they are encrypted.
fn prefer_formats(line: &RtcRtpTransceiver) {
    let Some(known) = RtcRtpReceiver::get_capabilities("video") else {
        return;
    };
    let Ok(known) = Reflect::get(&known, &"codecs".into()) else {
        return;
    };
    let known = Array::from(&known);
    let formats = Array::new();
    for name in ["video/VP9", "video/VP8", "video/rtx"] {
        for format in known.iter() {
            let kind = text(&format, "mimeType").unwrap_or_default();
            let options = text(&format, "sdpFmtpLine").unwrap_or_default();
            // Profile 0 of VP9 is the one that every browser knows.
            let special = options.contains("profile-id=") && !options.contains("profile-id=0");
            if kind.eq_ignore_ascii_case(name) && !special {
                formats.push(&format);
            }
        }
    }
    line.set_codec_preferences(&formats);
}
