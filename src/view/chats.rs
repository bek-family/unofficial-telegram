//! The chats: the bar with Sign out, then a row each — its picture, its
//! name, its last message, when, how many are unread — which opens it.

use bek_sdk::bek::host::host_api;
use bek_sdk::i18n::t;
use bek_sdk::ui::{self, ListTile, Node, Weight, badge, button, dialog, empty, icon, section};

use super::{name_of, picture, said};
use crate::model::Row;
use crate::{Msg, Telegram, when};

pub fn page(app: &Telegram) -> Node<Msg> {
    let body = if app.chats.is_empty() {
        let (title, hint) = if app.loaded {
            ("tg-no-chats", "tg-no-chats-hint")
        } else {
            ("tg-loading", "tg-loading-hint")
        };
        empty("forum", t(title), t(hint))
    } else {
        let now = (host_api::now_millis(), host_api::utc_offset());
        section(app.chats.iter().map(|row| line(app, row, now)))
    };
    let page =
        ui::page([bar(), body]).class("chats").child_if(super::problem(app.problem.as_ref()));
    if !app.asking {
        return page;
    }
    let buttons = [
        button(t("tg-keep-in"), Weight::Text, Msg::KeepIn),
        button(t("tg-log-out"), Weight::Filled, Msg::LogOut),
    ];
    Node::new("div").child(page).child(dialog(t("tg-log-out-ask"), t("tg-log-out-text"), buttons))
}

fn bar() -> Node<Msg> {
    let out = icon("power_settings_new").attr("aria-label", t("tg-log-out")).on_tap(Msg::AskLogOut);
    Node::new("x-app-bar").child(Node::new("span").text(t("tg-chats"))).child(out)
}

/// A chat's row.
fn line(app: &Telegram, row: &Row, (now, offset): (i64, i32)) -> Node<Msg> {
    let last = row.last.as_ref().map(|last| {
        let text = said(last);
        if last.out { format!("{}: {text}", t("tg-you")) } else { text }
    });
    let when = row.last.as_ref().map(|last| when::short(last.date, now, offset));
    let meta = Node::new("div")
        .class("meta")
        .child(Node::new("span").class("time").text(when.unwrap_or_default()))
        .child_if((row.unread > 0).then(|| badge(row.unread.to_string())));
    let tile = ListTile::new(name_of(app, row.peer))
        .leading(picture(app, row.peer))
        .trailing(meta)
        .on_tap(Msg::Open(row.peer));
    let tile = match last {
        Some(last) => tile.subtitle(last),
        None => tile,
    };
    tile.into()
}
