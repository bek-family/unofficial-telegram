//! What the app shows of Telegram's answers: the chats, a chat's
//! messages, and who and what they are.

use std::collections::HashMap;

use grammers_tl_types as tl;

/// A chat: a person, a group, a channel (a supergroup too).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PeerId {
    User(i64),
    Chat(i64),
    Channel(i64),
}

impl PeerId {
    #[must_use]
    pub fn of(peer: &tl::enums::Peer) -> Self {
        match peer {
            tl::enums::Peer::User(user) => PeerId::User(user.user_id),
            tl::enums::Peer::Chat(chat) => PeerId::Chat(chat.chat_id),
            tl::enums::Peer::Channel(channel) => PeerId::Channel(channel.channel_id),
        }
    }
}

/// A chat's name as shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Name {
    /// The account's own chat: Saved Messages.
    Saved,
    Named(String),
    /// A chat none of the answers named.
    Unknown,
}

/// Who and what the chats are: their names, and the hashes a request
/// about them carries.
#[derive(Debug, Default)]
pub struct Peers {
    people: HashMap<i64, Person>,
    groups: HashMap<i64, Group>,
}

#[derive(Debug)]
struct Person {
    name: String,
    hash: Option<i64>,
    me: bool,
}

#[derive(Debug)]
struct Group {
    title: String,
    hash: Option<i64>,
}

impl Peers {
    /// The people and groups an answer names, kept.
    pub fn take(&mut self, users: &[tl::enums::User], chats: &[tl::enums::Chat]) {
        for user in users {
            if let tl::enums::User::User(user) = user {
                let parts = [user.first_name.as_deref(), user.last_name.as_deref()];
                let name = parts.into_iter().flatten().collect::<Vec<_>>().join(" ");
                let kept = self.people.get(&user.id).and_then(|known| known.hash);
                // A "min" user carries no usable hash: the one known stays.
                let hash = if user.min { kept } else { user.access_hash.or(kept) };
                self.people.insert(user.id, Person { name, hash, me: user.is_self });
            }
        }
        for chat in chats {
            let (id, title, hash) = match chat {
                tl::enums::Chat::Chat(chat) => (chat.id, chat.title.clone(), None),
                tl::enums::Chat::Forbidden(chat) => (chat.id, chat.title.clone(), None),
                tl::enums::Chat::Channel(channel) => {
                    (channel.id, channel.title.clone(), channel.access_hash)
                }
                tl::enums::Chat::ChannelForbidden(channel) => {
                    (channel.id, channel.title.clone(), Some(channel.access_hash))
                }
                _ => continue,
            };
            let hash = hash.or_else(|| self.groups.get(&id).and_then(|known| known.hash));
            self.groups.insert(id, Group { title, hash });
        }
    }

    /// The name `peer` is shown by.
    #[must_use]
    pub fn name(&self, peer: PeerId) -> Name {
        match peer {
            PeerId::User(id) => match self.people.get(&id) {
                Some(person) if person.me => Name::Saved,
                Some(person) if !person.name.trim().is_empty() => Name::Named(person.name.clone()),
                _ => Name::Unknown,
            },
            PeerId::Chat(id) | PeerId::Channel(id) => {
                self.groups.get(&id).map_or(Name::Unknown, |group| Name::Named(group.title.clone()))
            }
        }
    }

    /// `peer` as a request names it; none for one whose hash is unknown.
    #[must_use]
    pub fn input(&self, peer: PeerId) -> Option<tl::enums::InputPeer> {
        Some(match peer {
            PeerId::User(id) => {
                let person = self.people.get(&id)?;
                if person.me {
                    return Some(tl::enums::InputPeer::PeerSelf);
                }
                let access_hash = person.hash?;
                tl::enums::InputPeer::User(tl::types::InputPeerUser { user_id: id, access_hash })
            }
            PeerId::Chat(chat_id) => {
                tl::enums::InputPeer::Chat(tl::types::InputPeerChat { chat_id })
            }
            PeerId::Channel(channel_id) => {
                let access_hash = self.groups.get(&channel_id)?.hash?;
                tl::enums::InputPeer::Channel(tl::types::InputPeerChannel {
                    channel_id,
                    access_hash,
                })
            }
        })
    }
}

/// What a message holds besides its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    Photo,
    Video,
    Voice,
    Music,
    Sticker,
    File,
    Location,
    Contact,
    Poll,
    /// A service message: someone joined, a title changed…
    Service,
    Other,
}

/// A message as a chat shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub id: i32,
    pub out: bool,
    /// When it was sent: Unix seconds.
    pub date: i32,
    pub text: String,
    pub media: Option<Media>,
    /// Who sent it, in a group.
    pub from: Option<PeerId>,
}

/// A chat in the list: who, its last message, how many are unread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub peer: PeerId,
    pub last: Option<Line>,
    pub unread: i32,
}

/// A message, as a line of its chat; none for an empty one.
#[must_use]
pub fn line(message: &tl::enums::Message) -> Option<(PeerId, Line)> {
    match message {
        tl::enums::Message::Message(message) => {
            let line = Line {
                id: message.id,
                out: message.out,
                date: message.date,
                text: message.message.clone(),
                media: message.media.as_ref().map(media_of),
                from: message.from_id.as_ref().map(PeerId::of),
            };
            Some((PeerId::of(&message.peer_id), line))
        }
        tl::enums::Message::Service(message) => {
            let line = Line {
                id: message.id,
                out: message.out,
                date: message.date,
                text: String::new(),
                media: Some(Media::Service),
                from: message.from_id.as_ref().map(PeerId::of),
            };
            Some((PeerId::of(&message.peer_id), line))
        }
        tl::enums::Message::Empty(_) => None,
    }
}

fn media_of(media: &tl::enums::MessageMedia) -> Media {
    match media {
        tl::enums::MessageMedia::Photo(_) => Media::Photo,
        tl::enums::MessageMedia::Document(document) => document_of(document),
        tl::enums::MessageMedia::Geo(_)
        | tl::enums::MessageMedia::GeoLive(_)
        | tl::enums::MessageMedia::Venue(_) => Media::Location,
        tl::enums::MessageMedia::Contact(_) => Media::Contact,
        tl::enums::MessageMedia::Poll(_) => Media::Poll,
        // A link's preview among the rest: its text says the link.
        _ => Media::Other,
    }
}

fn document_of(media: &tl::types::MessageMediaDocument) -> Media {
    if media.voice || media.round {
        return Media::Voice;
    }
    if media.video {
        return Media::Video;
    }
    let Some(tl::enums::Document::Document(document)) = &media.document else {
        return Media::File;
    };
    for attribute in &document.attributes {
        match attribute {
            tl::enums::DocumentAttribute::Sticker(_)
            | tl::enums::DocumentAttribute::CustomEmoji(_) => {
                return Media::Sticker;
            }
            tl::enums::DocumentAttribute::Video(_) => return Media::Video,
            tl::enums::DocumentAttribute::Audio(audio) if audio.voice => return Media::Voice,
            tl::enums::DocumentAttribute::Audio(_) => return Media::Music,
            _ => {}
        }
    }
    Media::File
}

/// The chats of a `messages.getDialogs` answer, in its order.
pub fn dialogs(answer: tl::enums::messages::Dialogs, peers: &mut Peers) -> Vec<Row> {
    let (dialogs, messages, chats, users) = match answer {
        tl::enums::messages::Dialogs::Dialogs(all) => {
            (all.dialogs, all.messages, all.chats, all.users)
        }
        tl::enums::messages::Dialogs::Slice(some) => {
            (some.dialogs, some.messages, some.chats, some.users)
        }
        tl::enums::messages::Dialogs::NotModified(_) => return Vec::new(),
    };
    peers.take(&users, &chats);
    let lasts: HashMap<(PeerId, i32), Line> =
        messages.iter().filter_map(line).map(|(peer, line)| ((peer, line.id), line)).collect();
    dialogs
        .iter()
        .filter_map(|dialog| match dialog {
            tl::enums::Dialog::Dialog(dialog) => Some(dialog),
            _ => None,
        })
        .map(|dialog| {
            let peer = PeerId::of(&dialog.peer);
            let last = lasts.get(&(peer, dialog.top_message)).cloned();
            Row { peer, last, unread: dialog.unread_count }
        })
        .collect()
}

/// A chat's messages of a `messages.getHistory` answer, the oldest first.
pub fn history(answer: tl::enums::messages::Messages, peers: &mut Peers) -> Vec<Line> {
    let (messages, chats, users) = match answer {
        tl::enums::messages::Messages::Messages(all) => (all.messages, all.chats, all.users),
        tl::enums::messages::Messages::Slice(some) => (some.messages, some.chats, some.users),
        tl::enums::messages::Messages::ChannelMessages(channel) => {
            (channel.messages, channel.chats, channel.users)
        }
        tl::enums::messages::Messages::NotModified(_) => return Vec::new(),
    };
    peers.take(&users, &chats);
    let mut lines: Vec<Line> = messages.iter().filter_map(line).map(|(_, line)| line).collect();
    lines.reverse();
    lines
}
