//! The link against Telegram's test servers, from this machine: run with
//! `cargo test -- --ignored`.

use std::collections::HashMap;

use grammers_tl_types::{self as tl, Deserializable, Serializable};

use super::{Event, Hello, Link};
use crate::dc::Dc;
use crate::net::{Got, Net};

/// `TDLib`'s example's API key, which Telegram publishes for trying the
/// API; used here on the test servers only, never in the app.
pub const TEST_API_ID: i32 = 94575;
pub const TEST_API_HASH: &str = "a3406de8d171bb422bb6ddf3bbd800e2";

/// This machine's network: each post answered before it returns.
#[derive(Default)]
pub struct Here {
    answers: HashMap<u32, Got>,
    next: u32,
}

impl Net for Here {
    fn post(&mut self, url: &str, body: Vec<u8>) -> Result<u32, String> {
        let got =
            match ureq::post(url).header("Content-Type", "application/octet-stream").send(&body) {
                Ok(mut answer) if answer.status() == 200 => {
                    Got::Body(answer.body_mut().read_to_vec().map_err(|why| why.to_string())?)
                }
                Ok(answer) => Got::Status(answer.status().as_u16()),
                Err(why) => Got::Failed(why.to_string()),
            };
        self.next += 1;
        self.answers.insert(self.next, got);
        Ok(self.next)
    }

    fn got(&mut self, id: u32) -> Got {
        self.answers.remove(&id).unwrap_or(Got::Waiting)
    }
}

pub fn hello() -> Hello {
    Hello {
        api_id: TEST_API_ID,
        device: "Bek".to_owned(),
        system: "Bek OS".to_owned(),
        version: "0.1.0".to_owned(),
        language: "en".to_owned(),
    }
}

/// Pumps until the request tagged `tag` is answered.
pub fn answer_of(link: &mut Link<u32>, net: &mut Here, tag: u32) -> super::Answer {
    for _ in 0..40 {
        for event in link.pump(net, 0) {
            match event {
                Event::Answered(answered, answer) if answered == tag => return answer,
                Event::Broken(why) => panic!("broken: {why}"),
                _ => {}
            }
        }
    }
    panic!("no answer to {tag}");
}

#[test]
#[ignore = "reaches Telegram's test servers"]
fn a_key_is_made_and_a_request_answered() {
    let dc = Dc { id: 2, test: true };
    let (mut link, mut net) = (Link::new(dc, hello()), Here::default());
    link.call(1, tl::functions::help::GetConfig {}.to_bytes());
    let config = answer_of(&mut link, &mut net, 1).expect("the config");
    let tl::enums::Config::Config(config) = tl::enums::Config::from_bytes(&config).unwrap();
    assert!(config.test_mode && config.this_dc == 2);
    link.call(2, tl::functions::help::GetNearestDc {}.to_bytes());
    assert!(answer_of(&mut link, &mut net, 2).is_ok(), "a second request, ungreeted");
}
