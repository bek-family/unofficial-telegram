//! A link with its key: answers read and matched to their requests,
//! requests sealed and posted, a post held open for updates.

use grammers_mtproto::DequeBuffer;
use grammers_mtproto::mtp::{Deserialization, Mtp};
use grammers_tl_types::{self as tl, Serializable};

use super::{Event, HOLD_MS, Link, MOST_POSTS, PAUSE_MS, Post, Refusal, Stage};
use crate::net::{Got, Net};

impl<T> Link<T> {
    pub(super) fn pump_ready(&mut self, net: &mut impl Net, now: i64) -> Vec<Event<T>> {
        let mut events = Vec::new();
        self.take_answers(net, now, &mut events);
        if let Some(hold) = self.hold {
            match net.got(hold) {
                Got::Waiting => {}
                Got::Body(body) => {
                    self.hold = None;
                    self.read(body, &mut events);
                }
                Got::Status(404) => return self.broken("the server knows no such key".to_owned()),
                Got::Status(_) | Got::Failed(_) => {
                    self.hold = None;
                    self.resume_at = now + PAUSE_MS;
                }
            }
        }
        if matches!(self.stage, Stage::Ready(_)) && now >= self.resume_at {
            self.send(net, now);
            self.listen(net);
        }
        events
    }

    /// The posts answered: their answers read; those that failed, their
    /// requests sent again after a pause.
    fn take_answers(&mut self, net: &mut impl Net, now: i64, events: &mut Vec<Event<T>>) {
        let posts = std::mem::take(&mut self.posts);
        for post in posts {
            match net.got(post.id) {
                Got::Waiting => self.posts.push(post),
                Got::Body(body) => self.read(body, events),
                Got::Status(404) => {
                    events.extend(self.broken("the server knows no such key".to_owned()));
                    return;
                }
                Got::Status(_) | Got::Failed(_) => {
                    self.again(&post.members);
                    self.resume_at = now + PAUSE_MS;
                }
            }
        }
    }

    /// An answer's messages: results matched to their requests, refusals,
    /// requests to send again, updates.
    fn read(&mut self, mut body: Vec<u8>, events: &mut Vec<Event<T>>) {
        let Stage::Ready(mtp) = &mut self.stage else {
            return;
        };
        if body.is_empty() {
            return;
        }
        let messages = match mtp.deserialize(&mut body) {
            Ok(messages) => messages,
            Err(why) => {
                events.extend(self.broken(format!("{why:?}")));
                return;
            }
        };
        for message in messages {
            self.take(message, events);
        }
    }

    fn take(&mut self, message: Deserialization, events: &mut Vec<Event<T>>) {
        match message {
            Deserialization::RpcResult(result) => {
                self.answered(result.msg_id);
                if let Some(call) = self.waiting.remove(&result.msg_id) {
                    events.push(Event::Answered(call.tag, Ok(result.body)));
                }
            }
            Deserialization::RpcError(error) => {
                self.answered(error.msg_id);
                if let Some(call) = self.waiting.remove(&error.msg_id) {
                    let refusal = Refusal {
                        code: error.error.error_code,
                        message: error.error.error_message,
                    };
                    events.push(Event::Answered(call.tag, Err(refusal)));
                }
            }
            Deserialization::BadMessage(bad) if bad.retryable() || !bad.fatal() => {
                let members = self.members_of(bad.msg_id);
                self.again(&members);
            }
            Deserialization::BadMessage(bad) => {
                events.extend(self.broken(bad.description().to_owned()));
            }
            Deserialization::Update(update) | Deserialization::OwnUpdate { update, .. } => {
                events.push(Event::Updated(update));
            }
            Deserialization::Failure(failure) => {
                if let Some(call) = self.waiting.remove(&failure.msg_id) {
                    let refusal = Refusal { code: -1, message: format!("{:?}", failure.error) };
                    events.push(Event::Answered(call.tag, Err(refusal)));
                }
            }
        }
    }

    /// The greeting answered: the connection knows who it is.
    fn answered(&mut self, id: grammers_mtproto::MsgId) {
        if self.greeting == Some(id) {
            self.greeting = None;
        }
    }

    /// The messages a message identifier stands for: a container's, or its
    /// own.
    fn members_of(&self, id: grammers_mtproto::MsgId) -> Vec<grammers_mtproto::MsgId> {
        let post = self.posts.iter().find(|post| post.container == Some(id));
        post.map_or_else(|| vec![id], |post| post.members.clone())
    }

    /// Requests sent again, before those waiting; a greeting among them
    /// greets again.
    fn again(&mut self, members: &[grammers_mtproto::MsgId]) {
        for id in members.iter().rev() {
            if let Some(call) = self.waiting.remove(id) {
                if self.greeting == Some(*id) {
                    (self.greeting, self.greeted) = (None, false);
                }
                self.queue.push_front(call);
            }
        }
    }

    /// The requests waiting sealed and posted, as many as fit, in at most
    /// two posts at once.
    fn send(&mut self, net: &mut impl Net, now: i64) {
        let url = self.dc.url();
        while self.posts.len() < MOST_POSTS && !self.queue.is_empty() {
            let Stage::Ready(mtp) = &mut self.stage else {
                return;
            };
            let mut buffer = DequeBuffer::with_capacity(0, 0);
            let mut members = Vec::new();
            while let Some(call) = self.queue.front() {
                let body =
                    if self.greeted { call.body.clone() } else { greet(&self.hello, &call.body) };
                let Some(id) = mtp.push(&mut buffer, &body) else {
                    break;
                };
                if !self.greeted {
                    (self.greeting, self.greeted) = (Some(id), true);
                }
                members.push(id);
                let call = self.queue.pop_front().expect("the call just pushed");
                self.waiting.insert(id, call);
            }
            let container = mtp.finalize(&mut buffer);
            if buffer.is_empty() {
                return;
            }
            let carried = !members.is_empty();
            let Ok(id) = net.post(&url, buffer.as_ref().to_vec()) else {
                self.again(&members);
                self.resume_at = now + PAUSE_MS;
                return;
            };
            self.posts.push(Post { id, members, container });
            if !carried {
                // Only the protocol's own messages went (the salts asked
                // for): the requests go once it has answered.
                return;
            }
        }
    }

    /// One post held open by the server, while the link listens.
    fn listen(&mut self, net: &mut impl Net) {
        if !self.listening || self.hold.is_some() || !self.greeted {
            return;
        }
        let Stage::Ready(mtp) = &mut self.stage else {
            return;
        };
        let wait = tl::enums::HttpWait::Wait(tl::types::HttpWait {
            max_delay: 500,
            wait_after: 150,
            max_wait: HOLD_MS,
        });
        let mut buffer = DequeBuffer::with_capacity(0, 0);
        let _ = mtp.push(&mut buffer, &wait.to_bytes());
        mtp.finalize(&mut buffer);
        if !buffer.is_empty() {
            self.hold = net.post(&self.dc.url(), buffer.as_ref().to_vec()).ok();
        }
    }
}

/// `body` wrapped as a connection's first request is: in the API's layer,
/// with who connects.
fn greet(hello: &super::Hello, body: &[u8]) -> Vec<u8> {
    tl::functions::InvokeWithLayer {
        layer: tl::LAYER,
        query: tl::functions::InitConnection {
            api_id: hello.api_id,
            device_model: hello.device.clone(),
            system_version: hello.system.clone(),
            app_version: hello.version.clone(),
            system_lang_code: hello.language.clone(),
            lang_pack: String::new(),
            lang_code: hello.language.clone(),
            proxy: None,
            params: None,
            query: Raw(body),
        },
    }
    .to_bytes()
}

/// A request already serialized, put inside another.
struct Raw<'a>(&'a [u8]);

impl Serializable for Raw<'_> {
    fn serialize(&self, sink: &mut impl FnMut(&[u8])) {
        sink(self.0);
    }
}
