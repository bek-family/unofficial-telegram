//! What a person's acts do: the API's key kept, a number signed in with
//! (its code, its password, a new account's name), a chat opened, a
//! message sent, the account signed out.

use bek_sdk::bek::host::host_api;

use crate::client::{Client, Problem};
use crate::model::Line;
use crate::net::Phone;
use crate::{Msg, Screen, Telegram, language, session};

/// An API hash's length, in hexadecimal digits.
const HASH_LENGTH: usize = 32;
/// The fewest digits a phone number has, its country's code with them.
const SHORTEST_PHONE: usize = 7;

impl Telegram {
    pub(crate) fn act(&mut self, message: Msg) {
        match message {
            Msg::KeysNext => self.keys_given(),
            Msg::PhoneNext => self.phone_given(),
            Msg::ChangeKeys => {
                let id = if self.saved.api_id > 0 {
                    self.saved.api_id.to_string()
                } else {
                    String::new()
                };
                self.show(Screen::Keys { id, hash: self.saved.api_hash.clone() });
            }
            Msg::CodeNext => self.code_given(),
            Msg::OtherPhone => self.show(Screen::Phone(String::new())),
            Msg::PasswordNext => self.password_given(),
            Msg::NameNext => self.name_given(),
            Msg::Open(peer) => self.open(peer),
            Msg::Back => self.back(),
            Msg::Send => self.send(),
            Msg::AskLogOut => self.asking = true,
            Msg::KeepIn => self.asking = false,
            Msg::LogOut => {
                (self.asking, self.busy) = (false, true);
                self.with_client(Client::log_out);
            }
            typed => self.typed(typed),
        }
    }

    /// What was typed, kept in its field.
    fn typed(&mut self, message: Msg) {
        match (&mut self.screen, message) {
            (Screen::Keys { id, .. }, Msg::ApiId(text)) => *id = text,
            (Screen::Keys { hash, .. }, Msg::ApiHash(text)) => *hash = text,
            (Screen::Phone(number), Msg::Phone(text)) => *number = text,
            (Screen::Code(code), Msg::Code(text)) => *code = text,
            (Screen::Password { typed, .. }, Msg::Password(text)) => *typed = text,
            (Screen::Name { first, .. }, Msg::First(text)) => *first = text,
            (Screen::Name { last, .. }, Msg::Last(text)) => *last = text,
            (_, Msg::Draft(text)) => self.draft = text,
            _ => return,
        }
        self.problem = None;
    }

    fn keys_given(&mut self) {
        let Screen::Keys { id, hash } = &self.screen else {
            return;
        };
        let id = id.trim().parse::<i32>().ok().filter(|id| *id > 0);
        let hash = hash.trim().to_ascii_lowercase();
        let hex = hash.len() == HASH_LENGTH && hash.chars().all(|c| c.is_ascii_hexdigit());
        let Some(id) = id.filter(|_| hex) else {
            self.problem = Some(Problem::Keys);
            return;
        };
        (self.saved.api_id, self.saved.api_hash) = (id, hash);
        if let Err(why) = session::save(&self.saved) {
            self.problem = Some(Problem::Other(why));
            return;
        }
        self.client = Some(Client::new(Phone, &self.keys(), &language()));
        self.show(Screen::Phone(String::new()));
    }

    fn phone_given(&mut self) {
        let Screen::Phone(number) = &self.screen else {
            return;
        };
        if number.chars().filter(char::is_ascii_digit).count() < SHORTEST_PHONE {
            self.problem = Some(Problem::Phone);
            return;
        }
        let number = number.clone();
        self.wait();
        self.with_client(|client| client.send_code(&number));
    }

    fn code_given(&mut self) {
        let Screen::Code(code) = &self.screen else {
            return;
        };
        if code.trim().is_empty() {
            self.problem = Some(Problem::Code);
            return;
        }
        let code = code.clone();
        self.wait();
        self.with_client(|client| client.sign_in(&code));
    }

    fn password_given(&mut self) {
        let Screen::Password { typed, .. } = &self.screen else {
            return;
        };
        let typed = typed.clone();
        self.wait();
        let checked = self.client.as_mut().is_some_and(|client| client.check_password(&typed));
        if !checked {
            (self.busy, self.problem) = (false, Some(Problem::Password));
        }
    }

    fn name_given(&mut self) {
        let Screen::Name { first, last } = &self.screen else {
            return;
        };
        if first.trim().is_empty() {
            self.problem = Some(Problem::Name);
            return;
        }
        let (first, last) = (first.clone(), last.clone());
        self.wait();
        self.with_client(|client| client.sign_up(&first, &last));
    }

    fn wait(&mut self) {
        (self.busy, self.problem) = (true, None);
    }

    fn open(&mut self, peer: crate::model::PeerId) {
        (self.lines, self.draft) = (Vec::new(), String::new());
        self.show(Screen::Chat(peer));
        let opened = self.client.as_mut().is_some_and(|client| client.open(peer));
        if !opened {
            self.problem = Some(Problem::Other("PEER_ID_INVALID".to_owned()));
        }
    }

    fn back(&mut self) {
        match self.screen {
            Screen::Chat(_) => {
                self.show(Screen::Chats);
                self.lines.clear();
                self.with_client(Client::load_chats);
            }
            Screen::Code(_) | Screen::Password { .. } | Screen::Name { .. } => {
                self.show(Screen::Phone(String::new()));
            }
            _ => {}
        }
    }

    /// The message written sent; shown at once, the chat's own copy taking
    /// its place once the server has it.
    fn send(&mut self) {
        let Screen::Chat(peer) = self.screen else {
            return;
        };
        let text = self.draft.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let sent = self.client.as_mut().is_some_and(|client| client.send(peer, &text));
        if !sent {
            self.problem = Some(Problem::Other("PEER_ID_INVALID".to_owned()));
            return;
        }
        let date = i32::try_from(host_api::now_millis() / 1000).unwrap_or(0);
        self.lines.push(Line { id: 0, out: true, date, text, media: None, from: None });
        self.draft.clear();
    }
}
