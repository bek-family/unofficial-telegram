//! Telegram, unofficially: a Bek app that signs in to a Telegram account
//! with an API key of the person's own, shows its chats and a chat's
//! messages, and sends text, over Telegram's own protocol (`MTProto`) posted
//! to its servers' HTTPS addresses. Photos, files and calls are not its
//! yet: a message that holds one says what it holds.

pub mod client;
pub mod dc;
pub mod link;
pub mod model;
pub mod net;
pub mod session;
mod view;
mod when;

use bek_sdk::bek::host::host_api;
use bek_sdk::ui::{App, Node};

use crate::client::{Client, Keys, News, Problem};
use crate::model::{Line, PeerId, Row};
use crate::net::Phone;
use crate::session::Saved;

/// What the app shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The API's key asked for: its number and its hash, as typed.
    Keys {
        id: String,
        hash: String,
    },
    Phone(String),
    Code(String),
    Password {
        hint: String,
        typed: String,
    },
    Name {
        first: String,
        last: String,
    },
    Chats,
    Chat(PeerId),
}

/// What a person does.
#[derive(Clone, Debug)]
pub enum Msg {
    ApiId(String),
    ApiHash(String),
    KeysNext,
    Phone(String),
    PhoneNext,
    ChangeKeys,
    Code(String),
    CodeNext,
    OtherPhone,
    Password(String),
    PasswordNext,
    First(String),
    Last(String),
    NameNext,
    Open(PeerId),
    Back,
    Draft(String),
    Send,
    /// Signing out asked about, kept from, done.
    AskLogOut,
    KeepIn,
    LogOut,
}

/// The app: what it keeps, the connection, what it shows.
pub struct Telegram {
    pub screen: Screen,
    saved: Saved,
    client: Option<Client<Phone>>,
    pub chats: Vec<Row>,
    pub lines: Vec<Line>,
    pub draft: String,
    /// A request under way the screen waits for.
    pub busy: bool,
    pub problem: Option<Problem>,
    /// Whether the chats have come once.
    pub loaded: bool,
    /// Whether signing out is being asked about.
    pub asking: bool,
}

impl Default for Telegram {
    fn default() -> Self {
        let saved = session::load().unwrap_or_default();
        let mut app = Self {
            screen: Screen::Keys { id: String::new(), hash: String::new() },
            saved,
            client: None,
            chats: Vec::new(),
            lines: Vec::new(),
            draft: String::new(),
            busy: false,
            problem: None,
            loaded: false,
            asking: false,
        };
        app.start();
        app
    }
}

impl Telegram {
    /// The app as what it kept says: its key asked for, a number to sign in
    /// with, or the chats of the account signed in.
    fn start(&mut self) {
        if self.saved.api_id == 0 {
            return;
        }
        let keys = self.keys();
        let account = self.saved.account.clone();
        let signed_in =
            account.and_then(|account| Client::signed_in(Phone, &keys, &language(), &account));
        if let Some(mut client) = signed_in {
            client.load_chats();
            self.client = Some(client);
            self.screen = Screen::Chats;
        } else {
            self.client = Some(Client::new(Phone, &keys, &language()));
            self.screen = Screen::Phone(String::new());
        }
    }

    fn keys(&self) -> Keys {
        Keys { api_id: self.saved.api_id, api_hash: self.saved.api_hash.clone() }
    }

    /// The name a chat is shown by.
    #[must_use]
    pub fn name(&self, peer: PeerId) -> model::Name {
        self.client.as_ref().map_or(model::Name::Unknown, |client| client.peers.name(peer))
    }

    /// Answers taken in, requests posted, and the app woken again when the
    /// connection waits out a pause: whether anything changed.
    fn pump(&mut self) -> bool {
        let now = host_api::now_millis();
        let Some(client) = self.client.as_mut() else {
            return false;
        };
        let news = client.pump(now);
        if let Some(pause) = client.wake_in(now) {
            host_api::request_frame(u32::try_from(pause).unwrap_or(u32::MAX));
        }
        let changed = !news.is_empty();
        for item in news {
            self.hear(item);
        }
        changed
    }

    fn hear(&mut self, news: News) {
        match news {
            News::CodeSent => self.show(Screen::Code(String::new())),
            News::NeedPassword(hint) => self.show(Screen::Password { hint, typed: String::new() }),
            News::NeedName => self.show(Screen::Name { first: String::new(), last: String::new() }),
            News::SignedIn(account) => {
                self.saved.account = Some(account);
                let _ = session::save(&self.saved);
                self.show(Screen::Chats);
                self.with_client(Client::load_chats);
            }
            News::Chats(rows) => (self.chats, self.loaded) = (rows, true),
            News::History(peer, lines) if self.screen == Screen::Chat(peer) => self.lines = lines,
            News::History(..) => {}
            News::Sent(_) | News::Changed => self.reload(),
            News::LoggedOut | News::Problem(Problem::Gone) => self.forget(),
            News::Problem(problem) => (self.problem, self.busy) = (Some(problem), false),
        }
    }

    fn show(&mut self, screen: Screen) {
        (self.screen, self.busy, self.problem) = (screen, false, None);
    }

    fn with_client(&mut self, act: impl FnOnce(&mut Client<Phone>)) {
        if let Some(client) = self.client.as_mut() {
            act(client);
        }
    }

    /// The chats, and the chat open, loaded again.
    fn reload(&mut self) {
        let open = match self.screen {
            Screen::Chat(peer) => Some(peer),
            _ => None,
        };
        self.with_client(|client| {
            client.load_chats();
            if let Some(peer) = open {
                client.open(peer);
            }
        });
    }

    /// The account forgotten on this device: a number asked for again.
    fn forget(&mut self) {
        self.saved.account = None;
        let _ = session::save(&self.saved);
        (self.chats, self.lines, self.loaded) = (Vec::new(), Vec::new(), false);
        self.client = Some(Client::new(Phone, &self.keys(), &language()));
        self.show(Screen::Phone(String::new()));
    }
}

impl App for Telegram {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        view::page(self)
    }

    fn update(&mut self, message: Msg) {
        self.act(message);
        self.pump();
    }

    fn back(&self) -> Option<Msg> {
        if self.asking {
            return Some(Msg::KeepIn);
        }
        match self.screen {
            Screen::Chat(_) | Screen::Code(_) | Screen::Password { .. } | Screen::Name { .. } => {
                Some(Msg::Back)
            }
            _ => None,
        }
    }

    /// What the server answered taken in.
    fn refresh(&mut self) -> bool {
        self.pump()
    }
}

/// The language the phone speaks, as Telegram is told it: `uz`.
fn language() -> String {
    let locale = host_api::locale();
    locale.split(['-', '_']).next().unwrap_or("en").to_owned()
}

mod act;

bek_sdk::run!(Telegram);
