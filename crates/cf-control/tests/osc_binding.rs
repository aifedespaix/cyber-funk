//! Bindings OSC libres (J3-05) : une adresse que le serveur ne connaît pas est transmise telle quelle, et un profil
//! la lie à l'action de son choix. Test d'intégration en boucle locale : UDP ─▶ serveur ─▶ table des profils ─▶ action.

#![cfg(feature = "osc")]
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "fichier de test")]

use std::net::UdpSocket;
use std::time::Duration;

use cf_control::{
    Action, ActionTemplate, Binding, ControlProfile, InputSource, Mapper, OscInput, OscItem, RawEvent, RawInput,
};
use rosc::{OscMessage, OscPacket, OscType};

#[test]
fn an_osc_address_bound_in_a_profile_runs_its_action_after_a_udp_round_trip() {
    let mut profile = ControlProfile::new("osc-libre");
    profile.bindings.push(Binding::new(
        InputSource::Osc {
            address: "/pad/7".to_owned(),
        },
        ActionTemplate::Go,
    ));
    let (mut mapper, _) = Mapper::from_profiles(&[&profile]).expect("profil valide");

    let osc = OscInput::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let client = UdpSocket::bind("127.0.0.1:0").unwrap();
    let packet = OscPacket::Message(OscMessage {
        addr: "/pad/7".to_owned(),
        args: vec![OscType::Float(1.0)],
    });
    client
        .send_to(&rosc::encoder::encode(&packet).unwrap(), osc.local_addr())
        .unwrap();

    let mut mapped = None;
    for _ in 0..100 {
        if let Some(OscItem::Raw { address, value }) = osc.try_recv() {
            mapped = mapper.map(&RawInput {
                time_s: 1.0,
                event: RawEvent::Osc { address, value },
            });
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(mapped.map(|timed| timed.action), Some(Action::Go));
}
