//! The account, over a link to its data center: signing in (a code, a
//! password, a name for a new account), the chats, a chat's messages,
//! sending; updates heard while signed in.

mod answers;
#[cfg(all(test, not(target_family = "wasm")))]
mod tests;

use grammers_tl_types::{self as tl, Serializable};

use crate::dc::Dc;
use crate::link::{Event, Hello, Link};
use crate::model::{Line, PeerId, Peers, Row};
use crate::net::Net;
use crate::session::Account;

/// How many of a chat's last messages it shows, and how many chats.
const HISTORY: i32 = 50;
const CHATS: i32 = 50;

/// What a request was for, to know its answer by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    SendCode,
    SignIn,
    SignUp,
    Password,
    CheckPassword,
    State,
    Chats,
    History(PeerId),
    Send(PeerId),
    Read,
    LogOut,
}

/// What went wrong, as the person is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Phone,
    Code,
    CodeExpired,
    Password,
    Name,
    /// Too many tries: wait this many seconds.
    Flood(i32),
    /// The API's key is not one Telegram knows.
    Keys,
    /// The account signed out elsewhere, or its key is gone.
    Gone,
    Network(String),
    Other(String),
}

/// What the client tells the app.
#[derive(Debug)]
pub enum News {
    CodeSent,
    NeedPassword(String),
    NeedName,
    SignedIn(Account),
    Chats(Vec<Row>),
    History(PeerId, Vec<Line>),
    Sent(PeerId),
    /// Updates came: the chats, and the chat open, to load again.
    Changed,
    LoggedOut,
    Problem(Problem),
}

/// The API's key, from my.telegram.org.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keys {
    pub api_id: i32,
    pub api_hash: String,
}

/// The connection to the account, and what it knows.
pub struct Client<N> {
    net: N,
    hello: Hello,
    api_hash: String,
    link: Option<Link<Tag>>,
    key: Option<[u8; 256]>,
    phone: String,
    code_hash: String,
    password: Option<Box<tl::types::account::Password>>,
    pub peers: Peers,
    loading_chats: bool,
    chats_again: bool,
}

impl<N: Net> Client<N> {
    /// A client not signed in, speaking `language` to Telegram.
    pub fn new(net: N, keys: &Keys, language: &str) -> Self {
        let hello = Hello {
            api_id: keys.api_id,
            device: "Bek".to_owned(),
            system: "Bek OS".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            language: language.to_owned(),
        };
        Self {
            net,
            hello,
            api_hash: keys.api_hash.clone(),
            link: None,
            key: None,
            phone: String::new(),
            code_hash: String::new(),
            password: None,
            peers: Peers::default(),
            loading_chats: false,
            chats_again: false,
        }
    }

    /// A client signed in to `account`; none for an account kept unreadable.
    pub fn signed_in(net: N, keys: &Keys, language: &str, account: &Account) -> Option<Self> {
        let key = account.key()?;
        let mut client = Self::new(net, keys, language);
        let mut link = Link::with_key(account.dc(), client.hello.clone(), key);
        link.listening = true;
        client.link = Some(link);
        client.key = Some(key);
        client.call(Tag::State, &tl::functions::updates::GetState {});
        Some(client)
    }

    /// A code asked for, sent to `phone`'s Telegram or by SMS.
    pub fn send_code(&mut self, phone: &str) {
        self.phone = phone.chars().filter(char::is_ascii_digit).collect();
        let dc = Dc::for_phone(&self.phone);
        if self.link.as_ref().is_none_or(|link| link.dc() != dc) {
            self.connect(dc);
        }
        self.ask_code();
    }

    fn connect(&mut self, dc: Dc) {
        self.link = Some(Link::new(dc, self.hello.clone()));
        self.key = None;
    }

    fn ask_code(&mut self) {
        let settings = tl::types::CodeSettings {
            allow_flashcall: false,
            current_number: false,
            allow_app_hash: false,
            allow_missed_call: false,
            allow_firebase: false,
            unknown_number: false,
            logout_tokens: None,
            token: None,
            app_sandbox: None,
        };
        let request = tl::functions::auth::SendCode {
            phone_number: self.phone.clone(),
            api_id: self.hello.api_id,
            api_hash: self.api_hash.clone(),
            settings: tl::enums::CodeSettings::Settings(settings),
        };
        self.call(Tag::SendCode, &request);
    }

    /// Signed in with the code that came.
    pub fn sign_in(&mut self, code: &str) {
        let request = tl::functions::auth::SignIn {
            phone_number: self.phone.clone(),
            phone_code_hash: self.code_hash.clone(),
            phone_code: Some(code.trim().to_owned()),
            email_verification: None,
        };
        self.call(Tag::SignIn, &request);
    }

    /// A new account made, its name given.
    pub fn sign_up(&mut self, first: &str, last: &str) {
        let request = tl::functions::auth::SignUp {
            no_joined_notifications: false,
            phone_number: self.phone.clone(),
            phone_code_hash: self.code_hash.clone(),
            first_name: first.trim().to_owned(),
            last_name: last.trim().to_owned(),
        };
        self.call(Tag::SignUp, &request);
    }

    /// Signed in with the account's password (two-step verification):
    /// whether its proof could be made.
    pub fn check_password(&mut self, typed: &str) -> bool {
        let Some(proof) =
            self.password.as_deref().and_then(|password| answers::proof(password, typed))
        else {
            return false;
        };
        let request = tl::functions::auth::CheckPassword { password: proof };
        self.call(Tag::CheckPassword, &request);
        true
    }

    /// The chats loaded, again once more when asked while they load.
    pub fn load_chats(&mut self) {
        if self.loading_chats {
            self.chats_again = true;
            return;
        }
        self.loading_chats = true;
        let request = tl::functions::messages::GetDialogs {
            exclude_pinned: false,
            folder_id: None,
            offset_date: 0,
            offset_id: 0,
            offset_peer: tl::enums::InputPeer::Empty,
            limit: CHATS,
            hash: 0,
        };
        self.call(Tag::Chats, &request);
    }

    /// `peer`'s last messages loaded, and read: whether it can be.
    pub fn open(&mut self, peer: PeerId) -> bool {
        let Some(input) = self.peers.input(peer) else {
            return false;
        };
        let request = tl::functions::messages::GetHistory {
            peer: input.clone(),
            offset_id: 0,
            offset_date: 0,
            add_offset: 0,
            limit: HISTORY,
            max_id: 0,
            min_id: 0,
            hash: 0,
        };
        self.call(Tag::History(peer), &request);
        self.read(peer, input);
        true
    }

    fn read(&mut self, peer: PeerId, input: tl::enums::InputPeer) {
        if let (PeerId::Channel(channel_id), tl::enums::InputPeer::Channel(channel)) =
            (peer, &input)
        {
            let channel = tl::types::InputChannel { channel_id, access_hash: channel.access_hash };
            let request = tl::functions::channels::ReadHistory {
                channel: tl::enums::InputChannel::Channel(channel),
                max_id: 0,
            };
            self.call(Tag::Read, &request);
        } else {
            self.call(Tag::Read, &tl::functions::messages::ReadHistory { peer: input, max_id: 0 });
        }
    }

    /// `text` sent to `peer`: whether it can be.
    pub fn send(&mut self, peer: PeerId, text: &str) -> bool {
        let Some(input) = self.peers.input(peer) else {
            return false;
        };
        let request = answers::message(input, text);
        self.call(Tag::Send(peer), &request);
        true
    }

    /// The account signed out of this device.
    pub fn log_out(&mut self) {
        self.call(Tag::LogOut, &tl::functions::auth::LogOut {});
    }

    /// When the client wants to be pumped again without an answer coming,
    /// in milliseconds from `now`.
    #[must_use]
    pub fn wake_in(&self, now: i64) -> Option<i64> {
        self.link.as_ref().and_then(|link| link.wake_in(now))
    }

    /// Answers taken in and requests posted: what came of them. What the
    /// answers asked for (the password's parameters, a code at another
    /// data center, the chats again) is posted in the same pump.
    pub fn pump(&mut self, now: i64) -> Vec<News> {
        let mut news = Vec::new();
        for _ in 0..4 {
            let Some(link) = self.link.as_mut() else {
                break;
            };
            let events = link.pump(&mut self.net, now);
            if events.is_empty() {
                break;
            }
            for event in events {
                match event {
                    Event::Keyed(key) => self.key = Some(*key),
                    Event::Answered(tag, answer) => news.extend(self.answered(tag, answer)),
                    Event::Updated(_) => news.push(News::Changed),
                    Event::Broken(why) => news.push(self.broken(why)),
                }
            }
        }
        news
    }

    fn broken(&mut self, why: String) -> News {
        let signed_in = self.link.as_ref().is_some_and(|link| link.listening);
        self.link = None;
        self.loading_chats = false;
        if signed_in && why.contains("no such key") {
            News::Problem(Problem::Gone)
        } else {
            News::Problem(Problem::Network(why))
        }
    }

    fn call(&mut self, tag: Tag, request: &impl Serializable) {
        if let Some(link) = self.link.as_mut() {
            link.call(tag, request.to_bytes());
        }
    }
}
