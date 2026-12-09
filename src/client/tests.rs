//! The client against Telegram's test servers, from this machine: run with
//! `cargo test -- --ignored`.

use super::{Client, Keys, News, Problem};
use crate::link::tests::{Here, TEST_API_HASH, TEST_API_ID};

fn keys() -> Keys {
    Keys { api_id: TEST_API_ID, api_hash: TEST_API_HASH.to_owned() }
}

/// Pumps until the client tells something.
fn news_of(client: &mut Client<Here>) -> Vec<News> {
    for _ in 0..40 {
        let news = client.pump(0);
        if !news.is_empty() {
            return news;
        }
    }
    panic!("the client told nothing");
}

#[test]
#[ignore = "reaches Telegram's test servers"]
fn a_code_is_sent_and_a_wrong_one_refused() {
    let mut client = Client::new(Here::default(), &keys(), "en");
    let number = format!("+99966 2 {:04}", std::process::id() % 10_000);
    client.send_code(&number);
    let news = news_of(&mut client);
    assert!(matches!(news[..], [News::CodeSent]), "{news:?}");
    client.sign_in("00000");
    let news = news_of(&mut client);
    assert!(matches!(news[..], [News::Problem(Problem::Code)]), "{news:?}");
}

#[test]
#[ignore = "reaches Telegram's test servers"]
fn a_number_it_does_not_take_is_said() {
    let mut client = Client::new(Here::default(), &keys(), "en");
    client.send_code("+1 000");
    let news = news_of(&mut client);
    assert!(matches!(news[..], [News::Problem(Problem::Phone)]), "{news:?}");
}
