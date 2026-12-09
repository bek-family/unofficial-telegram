//! A chat open: Back, its picture and name in the bar; its messages as
//! bubbles, those that came at the left and those sent at the right, who
//! sent each in a group; the message being written at the foot.

use bek_sdk::bek::host::host_api;
use bek_sdk::i18n::t;
use bek_sdk::ui::{self, Node, empty, icon};

use super::{name_of, picture};
use crate::model::{Line, PeerId};
use crate::{Msg, Telegram, when};

pub fn page(app: &Telegram, peer: PeerId) -> Node<Msg> {
    let bar = Node::new("x-app-bar")
        .child(icon("arrow_back").attr("aria-label", t("tg-back")).on_tap(Msg::Back))
        .child(picture(app, peer))
        .child(Node::new("span").text(name_of(app, peer)));
    let group = !matches!(peer, PeerId::User(_));
    let now = (host_api::now_millis(), host_api::utc_offset());
    let bubbles = if app.lines.is_empty() {
        Node::new("div").class("bubbles").child(empty("chat", t("tg-loading"), ""))
    } else {
        // Opened on the latest message, which stays in sight as more come.
        Node::new("div")
            .class("bubbles")
            .attr("data-scroll", "end")
            .children(app.lines.iter().map(|line| bubble(app, line, group, now)))
    };
    ui::page([bar, bubbles, composer(&app.draft)])
        .class("chat")
        .child_if(super::problem(app.problem.as_ref()))
}

/// A message's bubble: who sent it in a group, what it says, when.
fn bubble(app: &Telegram, line: &Line, group: bool, (now, offset): (i64, i32)) -> Node<Msg> {
    let side = if line.out { "out" } else { "in" };
    let who = line
        .from
        .filter(|_| group && !line.out)
        .map(|from| Node::new("span").class("who").text(name_of(app, from)));
    let held = line.media.map(super::held);
    let text = Some(line.text.trim())
        .filter(|text| !text.is_empty())
        .map(|text| Node::new("span").class("said").text(text));
    let time = Node::new("span").class("time").text(when::short(line.date, now, offset));
    Node::new("div")
        .class("bubble")
        .class(side)
        .class_if("waiting", line.id == 0)
        .child_if(who)
        .child_if(held)
        .child_if(text)
        .child(time)
}

/// The message being written, and Send; Enter sends too.
fn composer(draft: &str) -> Node<Msg> {
    let field = Node::new("input")
        .attr("type", "text")
        .attr("value", draft)
        .attr("placeholder", t("tg-draft"))
        .on("input", |text| Msg::Draft(text.to_owned()))
        .on("submit", |_| Msg::Send)
        .focus();
    let send = Node::new("div")
        .class("send")
        .class_if("off", draft.trim().is_empty())
        .attr("aria-label", t("tg-send"))
        .child(icon("send"))
        .on_tap(Msg::Send);
    Node::new("div").class("composer").child(field).child(send)
}
