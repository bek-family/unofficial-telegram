//! Posts to Telegram's servers, through what the phone lends: `fetch`,
//! answered later. A trait, so that the protocol above it is tried on
//! this machine against the test servers.

use bek_sdk::bek::host::host_api::{self, HttpRequest};

/// A post's answer, once it has one.
#[derive(Debug, PartialEq, Eq)]
pub enum Got {
    Waiting,
    Body(Vec<u8>),
    /// Any status but 200: 404 says the server knows no such key.
    Status(u16),
    Failed(String),
}

/// What posts bytes and is asked for the answers.
pub trait Net {
    /// `body` posted to `url`: the post's number, or why it was refused.
    ///
    /// # Errors
    /// The network's refusal: too many under way, an origin not allowed.
    fn post(&mut self, url: &str, body: Vec<u8>) -> Result<u32, String>;

    /// Post `id`'s answer, given once.
    fn got(&mut self, id: u32) -> Got;
}

/// The phone's network.
#[derive(Debug, Default)]
pub struct Phone;

impl Net for Phone {
    fn post(&mut self, url: &str, body: Vec<u8>) -> Result<u32, String> {
        let headers = vec![("Content-Type".to_owned(), "application/octet-stream".to_owned())];
        host_api::fetch(&HttpRequest {
            method: "POST".to_owned(),
            url: url.to_owned(),
            headers,
            body,
        })
    }

    fn got(&mut self, id: u32) -> Got {
        match host_api::fetch_poll(id) {
            None => Got::Waiting,
            Some(Ok(answer)) if answer.status == 200 => Got::Body(answer.body),
            Some(Ok(answer)) => Got::Status(answer.status),
            Some(Err(why)) => Got::Failed(why),
        }
    }
}
