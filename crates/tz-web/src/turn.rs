// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Tests the TURN server in the settings.

use std::cell::Cell;
use std::rc::Rc;

use js_sys::Reflect;
use wasm_bindgen::JsCast;
use web_sys::{
    RtcConfiguration, RtcIceTransportPolicy, RtcPeerConnection, RtcPeerConnectionIceEvent,
};

use crate::dom::{Listener, Result, now, sleep, wait};
use crate::language::{Say, say};
use crate::settings::Settings;

const PATIENCE_MS: f64 = 5_000.0;

/// Asks the TURN server for a place, as a call would. Says in words how that went.
pub async fn test(settings: &Settings) -> Say {
    let answer = Rc::new(Cell::new(None));
    let Ok(connection) = ask(settings, &answer).await else {
        return say!("Your browser doesn’t accept this address.");
    };
    let start = now();
    while answer.get().is_none() && now() - start < PATIENCE_MS {
        sleep(50).await;
    }
    connection.0.close();
    answer.get().unwrap_or(say!("No answer from this server."))
}

async fn ask(
    settings: &Settings,
    answer: &Rc<Cell<Option<Say>>>,
) -> Result<(RtcPeerConnection, [Listener; 2])> {
    let config = RtcConfiguration::new();
    config.set_ice_servers(&settings.servers(true));
    config.set_ice_transport_policy(RtcIceTransportPolicy::Relay);
    let connection = RtcPeerConnection::new_with_configuration(&config)?;
    let found = Rc::clone(answer);
    let on_address = Listener::new(&connection, "icecandidate", move |event| {
        let address = event
            .unchecked_into::<RtcPeerConnectionIceEvent>()
            .candidate();
        if address.is_some_and(|address| address.candidate().contains(" relay ")) {
            found.set(Some(say!("Works.")));
        }
    });
    let refused = Rc::clone(answer);
    let on_error = Listener::new(&connection, "icecandidateerror", move |event| {
        let code = Reflect::get(&event, &"errorCode".into())
            .ok()
            .and_then(|code| code.as_f64());
        if code == Some(401.0) && refused.get().is_none() {
            refused.set(Some(say!("Wrong username or password.")));
        }
    });
    connection.create_data_channel("test");
    let offer = wait(connection.create_offer()).await?;
    wait(connection.set_local_description(&offer.unchecked_into())).await?;
    Ok((connection, [on_address, on_error]))
}
