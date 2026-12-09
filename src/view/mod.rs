//! The app's pages, made from its state: the doors (the API's key, the
//! number, its code, the password, a new account's name), the chats, a
//! chat open.

mod chat;
mod chats;
mod doors;

use bek_sdk::i18n::{t, t_with};
use bek_sdk::ui::{Node, Tint, avatar, icon};

use crate::client::Problem;
use crate::model::{Line, Media, Name, PeerId};
use crate::{Msg, Screen, Telegram};

/// The page as the app is now.
pub fn page(app: &Telegram) -> Node<Msg> {
    match &app.screen {
        Screen::Keys { id, hash } => doors::keys(app, id, hash),
        Screen::Phone(number) => doors::phone(app, number),
        Screen::Code(code) => doors::code(app, code),
        Screen::Password { hint, typed } => doors::password(app, hint, typed),
        Screen::Name { first, last } => doors::name(app, first, last),
        Screen::Chats => chats::page(app),
        Screen::Chat(peer) => chat::page(app, *peer),
    }
}

/// A field with its label over it: what is typed goes to `typed`, Enter
/// to `enter`.
fn field(
    label: String,
    (kind, value, hint): (&str, &str, &str),
    typed: fn(String) -> Msg,
    enter: Msg,
) -> Node<Msg> {
    let input = Node::new("input")
        .attr("type", kind)
        .attr("value", value)
        .attr("placeholder", hint)
        .on("input", move |text| typed(text.to_owned()))
        .on("submit", move |_| enter.clone());
    // Keyed by its label: a door's field is an element of its own, given the
    // keyboard, not the last door's field kept in its place.
    Node::new("x-field").key(label.clone()).child(Node::new("label").text(label)).child(input)
}

/// What went wrong, in the person's words, under what it is about.
fn problem(problem: Option<&Problem>) -> Option<Node<Msg>> {
    let said = match problem? {
        Problem::Phone => t("tg-problem-phone"),
        Problem::Code => t("tg-problem-code"),
        Problem::CodeExpired => t("tg-problem-code-expired"),
        Problem::Password => t("tg-problem-password"),
        Problem::Name => t("tg-problem-name"),
        Problem::Flood(seconds) => t_with("tg-problem-flood", &[("seconds", (*seconds).into())]),
        Problem::Keys => t("tg-problem-keys"),
        Problem::Gone => t("tg-problem-gone"),
        Problem::Network(why) => t_with("tg-problem-network", &[("why", why.as_str().into())]),
        Problem::Other(why) => t_with("tg-problem-other", &[("why", why.as_str().into())]),
    };
    Some(Node::new("p").class("problem").text(said))
}

/// A chat's name as shown.
fn name_of(app: &Telegram, peer: PeerId) -> String {
    match app.name(peer) {
        Name::Saved => t("tg-saved"),
        Name::Named(name) => name,
        Name::Unknown => t("tg-unknown"),
    }
}

/// A chat's picture: its name's first letter on a color its name picks,
/// a bookmark for Saved Messages.
fn picture(app: &Telegram, peer: PeerId) -> Node<Msg> {
    match app.name(peer) {
        Name::Saved => avatar("", Tint::Blue).child(icon("bookmark")),
        name => {
            let label = match name {
                Name::Named(name) => name,
                _ => String::new(),
            };
            let letter: String = label
                .chars()
                .find(|c| c.is_alphanumeric())
                .into_iter()
                .flat_map(char::to_uppercase)
                .collect();
            avatar(&letter, tint(&label))
        }
    }
}

/// What a message says, as a line of text: what it holds, then its text.
fn said(line: &Line) -> String {
    let held = line.media.map(|media| t(media_word(media)));
    match (held, line.text.trim()) {
        (Some(held), "") => held,
        (Some(held), text) => format!("{held} · {text}"),
        (None, text) => text.to_owned(),
    }
}

/// What a message holds, as its icon and its word.
fn media_word(media: Media) -> &'static str {
    media_of(media).1
}

fn media_of(media: Media) -> (&'static str, &'static str) {
    match media {
        Media::Photo => ("image", "tg-photo"),
        Media::Video => ("videocam", "tg-video"),
        Media::Voice => ("mic", "tg-voice"),
        Media::Music => ("music_note", "tg-music"),
        Media::Sticker => ("emoji_emotions", "tg-sticker"),
        Media::File => ("description", "tg-file"),
        Media::Location => ("location_on", "tg-location"),
        Media::Contact => ("person", "tg-contact"),
        Media::Poll => ("checklist", "tg-poll"),
        Media::Service => ("info", "tg-service"),
        Media::Other => ("chat_bubble", "tg-other"),
    }
}

/// What a message holds, as a bubble shows it: its icon and its word.
fn held(media: Media) -> Node<Msg> {
    let (glyph, word) = media_of(media);
    Node::new("span").class("held").child(icon(glyph)).child(Node::new("span").text(t(word)))
}

/// The color a name picks for its picture.
fn tint(label: &str) -> Tint {
    const TINTS: [Tint; 8] = [
        Tint::Blue,
        Tint::Green,
        Tint::Purple,
        Tint::Orange,
        Tint::Teal,
        Tint::Pink,
        Tint::Grass,
        Tint::Indigo,
    ];
    let picked = label
        .bytes()
        .fold(0usize, |sum, byte| sum.wrapping_mul(31).wrapping_add(usize::from(byte)));
    TINTS[picked % TINTS.len()]
}
