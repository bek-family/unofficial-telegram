//! The doors to the account: the API's key, the first time; the number;
//! the code Telegram sent; the password of two-step verification; a new
//! account's name.

use bek_sdk::i18n::{t, t_with};
use bek_sdk::ui::{Node, Weight, button, icon, page, title};

use super::{field, problem};
use crate::{Msg, Telegram};

/// A door's page: its icon, the app's name, what to do, its fields, what
/// went wrong, and its button — "Wait…" while a request is under way.
fn door(
    app: &Telegram,
    (glyph, lead): (&str, String),
    fields: Vec<Node<Msg>>,
    next: (&str, Msg),
) -> Node<Msg> {
    let (words, message) = next;
    let words = if app.busy { t("tg-wait") } else { t(words) };
    let go = button(words, Weight::Filled, message).class_if("busy", app.busy);
    page([
        icon(glyph).class("door-icon"),
        title(t("tg-title")),
        Node::new("p").class("lead").text(lead),
    ])
    .children(fields)
    .child_if(problem(app.problem.as_ref()))
    .child(go)
    .class("door")
}

/// The API's key asked for, with where to get one.
pub fn keys(app: &Telegram, id: &str, hash: &str) -> Node<Msg> {
    let fields = vec![
        field(t("tg-api-id"), ("text", id, "1234567"), Msg::ApiId, Msg::KeysNext).focus(),
        field(
            t("tg-api-hash"),
            ("text", hash, &t("tg-api-hash-hint")),
            Msg::ApiHash,
            Msg::KeysNext,
        ),
    ];
    door(app, ("key", t("tg-keys-text")), fields, ("tg-continue", Msg::KeysNext))
        .child(Node::new("p").class("promise").text(t("tg-unofficial")))
}

/// The number signed in with.
pub fn phone(app: &Telegram, number: &str) -> Node<Msg> {
    let fields = vec![
        field(t("tg-phone"), ("tel", number, "+998 90 123 45 67"), Msg::Phone, Msg::PhoneNext)
            .focus(),
    ];
    door(app, ("smartphone", t("tg-phone-text")), fields, ("tg-next", Msg::PhoneNext))
        .child(button(t("tg-change-keys"), Weight::Text, Msg::ChangeKeys))
        .child(Node::new("p").class("promise").text(t("tg-unofficial")))
}

/// The code Telegram sent.
pub fn code(app: &Telegram, code: &str) -> Node<Msg> {
    let fields =
        vec![field(t("tg-code"), ("text", code, "12345"), Msg::Code, Msg::CodeNext).focus()];
    door(app, ("sms", t("tg-code-text")), fields, ("tg-sign-in", Msg::CodeNext)).child(button(
        t("tg-other-phone"),
        Weight::Text,
        Msg::OtherPhone,
    ))
}

/// The account's password, its hint in the field.
pub fn password(app: &Telegram, hint: &str, typed: &str) -> Node<Msg> {
    let hint =
        if hint.is_empty() { String::new() } else { t_with("tg-hint", &[("hint", hint.into())]) };
    let fields = vec![
        field(t("tg-password"), ("password", typed, &hint), Msg::Password, Msg::PasswordNext)
            .focus(),
    ];
    door(app, ("lock", t("tg-password-text")), fields, ("tg-sign-in", Msg::PasswordNext))
}

/// A new account's name.
pub fn name(app: &Telegram, first: &str, last: &str) -> Node<Msg> {
    let fields = vec![
        field(t("tg-first-name"), ("text", first, ""), Msg::First, Msg::NameNext).focus(),
        field(t("tg-last-name"), ("text", last, ""), Msg::Last, Msg::NameNext),
    ];
    door(app, ("person_add", t("tg-name-text")), fields, ("tg-create", Msg::NameNext))
}
