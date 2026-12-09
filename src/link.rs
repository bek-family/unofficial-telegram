//! One data center's connection. Its authorization key is made first, in
//! three plain exchanges. Then requests are sealed (`MTProto`, by grammers),
//! posted, and their answers matched back to them. While it listens, the
//! server holds one post open (`http_wait`) for what it has to tell: the
//! updates.

mod ready;
#[cfg(all(test, not(target_family = "wasm")))]
pub(crate) mod tests;

use std::collections::{HashMap, VecDeque};

use grammers_mtproto::mtp::{Deserialization, Encrypted, Mtp, Plain};
use grammers_mtproto::{DequeBuffer, MsgId, authentication};
use grammers_tl_types::{self as tl, Deserializable, Serializable};

use crate::dc::Dc;
use crate::net::{Got, Net};

/// Posts carrying requests at once, besides the one held open.
const MOST_POSTS: usize = 2;
/// How long the server holds a post open for updates, in milliseconds:
/// within the 30 seconds the phone gives a post.
const HOLD_MS: i32 = 25_000;
/// How long after a post failed posting begins again, in milliseconds.
pub const PAUSE_MS: i64 = 3_000;

/// What the server said to a request: its result, or its refusal.
pub type Answer = Result<Vec<u8>, Refusal>;

/// A request refused: `400 PHONE_CODE_INVALID`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub code: i32,
    pub message: String,
}

/// What a link reports.
#[derive(Debug)]
pub enum Event<T> {
    /// A new authorization key, made with the server: to keep.
    Keyed(Box<[u8; 256]>),
    /// The answer to the request tagged so.
    Answered(T, Answer),
    /// Updates the server sent, as a `tl::enums::Updates`'s bytes.
    Updated(Vec<u8>),
    /// The connection cannot go on, and why: a server that knows no such
    /// key, a key that could not be made.
    Broken(String),
}

/// Who connects, told with a connection's first request.
#[derive(Clone, Debug)]
pub struct Hello {
    pub api_id: i32,
    pub device: String,
    pub system: String,
    pub version: String,
    pub language: String,
}

/// A request waiting, or under way: its tag and its bytes.
struct Call<T> {
    tag: T,
    body: Vec<u8>,
}

/// A post under way: its number, and the messages it carries.
struct Post {
    id: u32,
    members: Vec<MsgId>,
    container: Option<MsgId>,
}

enum Stage {
    Keying(Box<Keying>),
    Ready(Box<Encrypted>),
    Broken,
}

/// The key being made: the exchange, the step it is at, its post.
struct Keying {
    plain: Plain,
    step: Option<Step>,
    post: Option<u32>,
}

enum Step {
    One(authentication::Step1),
    Two(authentication::Step2),
    Three(authentication::Step3),
}

/// A connection to one data center.
pub struct Link<T> {
    dc: Dc,
    hello: Hello,
    stage: Stage,
    /// The request that carried the greeting, until it is answered.
    greeting: Option<MsgId>,
    greeted: bool,
    queue: VecDeque<Call<T>>,
    waiting: HashMap<MsgId, Call<T>>,
    posts: Vec<Post>,
    hold: Option<u32>,
    /// Whether one post is kept open for the server's updates.
    pub listening: bool,
    /// When posting may begin again, after a post failed, in milliseconds.
    resume_at: i64,
}

impl<T> Link<T> {
    /// A connection to `dc` whose key is yet to be made.
    #[must_use]
    pub fn new(dc: Dc, hello: Hello) -> Self {
        let keying = Keying { plain: Plain::new(), step: None, post: None };
        Self::with_stage(dc, hello, Stage::Keying(Box::new(keying)))
    }

    /// A connection to `dc` with the key made before.
    #[must_use]
    pub fn with_key(dc: Dc, hello: Hello, key: [u8; 256]) -> Self {
        let mtp = Encrypted::build().finish(key);
        Self::with_stage(dc, hello, Stage::Ready(Box::new(mtp)))
    }

    fn with_stage(dc: Dc, hello: Hello, stage: Stage) -> Self {
        Self {
            dc,
            hello,
            stage,
            greeting: None,
            greeted: false,
            queue: VecDeque::new(),
            waiting: HashMap::new(),
            posts: Vec::new(),
            hold: None,
            listening: false,
            resume_at: 0,
        }
    }

    /// The data center it connects to.
    #[must_use]
    pub fn dc(&self) -> Dc {
        self.dc
    }

    /// Whether its key is made.
    #[must_use]
    pub fn ready(&self) -> bool {
        matches!(self.stage, Stage::Ready(_))
    }

    /// The request `body` (a serialized function) sent, its answer tagged
    /// `tag`.
    pub fn call(&mut self, tag: T, body: Vec<u8>) {
        self.queue.push_back(Call { tag, body });
    }

    /// When the link wants to be pumped again without an answer coming:
    /// after a pause, in milliseconds from `now`.
    #[must_use]
    pub fn wake_in(&self, now: i64) -> Option<i64> {
        (self.resume_at > now).then_some(self.resume_at - now)
    }

    /// Answers taken in and posts made: what came of them.
    pub fn pump(&mut self, net: &mut impl Net, now: i64) -> Vec<Event<T>> {
        match self.stage {
            Stage::Keying(_) => self.pump_keying(net),
            Stage::Ready(_) => self.pump_ready(net, now),
            Stage::Broken => Vec::new(),
        }
    }

    fn broken(&mut self, why: String) -> Vec<Event<T>> {
        self.stage = Stage::Broken;
        vec![Event::Broken(why)]
    }
}

/// The key's three exchanges.
impl<T> Link<T> {
    fn pump_keying(&mut self, net: &mut impl Net) -> Vec<Event<T>> {
        let url = self.dc.url();
        let Stage::Keying(keying) = &mut self.stage else {
            return Vec::new();
        };
        let Some(post) = keying.post else {
            let started = authentication::step1().map_err(|why| format!("{why:?}"));
            let posted = started.and_then(|(request, one)| {
                keying.step = Some(Step::One(one));
                post_plain(net, &url, &mut keying.plain, &request.to_bytes())
            });
            return match posted {
                Ok(id) => {
                    keying.post = Some(id);
                    Vec::new()
                }
                Err(why) => self.broken(why),
            };
        };
        let body = match net.got(post) {
            Got::Waiting => return Vec::new(),
            Got::Body(body) => body,
            Got::Status(status) => return self.broken(format!("HTTP {status}")),
            Got::Failed(why) => return self.broken(why),
        };
        match self.next_step(net, &url, body) {
            Ok(events) => events,
            Err(why) => self.broken(why),
        }
    }

    /// The answer to a step taken in: the next step posted, or the key made.
    fn next_step(
        &mut self,
        net: &mut impl Net,
        url: &str,
        mut body: Vec<u8>,
    ) -> Result<Vec<Event<T>>, String> {
        let Stage::Keying(keying) = &mut self.stage else {
            return Ok(Vec::new());
        };
        let answer = plain_body(&mut keying.plain, &mut body)?;
        let failed = |why: authentication::Error| format!("{why:?}");
        let unread = |why: tl::deserialize::Error| format!("{why:?}");
        let request = match keying.step.take() {
            Some(Step::One(one)) => {
                let pq = tl::enums::ResPq::from_bytes(&answer).map_err(unread)?;
                let (request, two) = authentication::step2(one, pq).map_err(failed)?;
                keying.step = Some(Step::Two(two));
                request.to_bytes()
            }
            Some(Step::Two(two)) => {
                let dh = tl::enums::ServerDhParams::from_bytes(&answer).map_err(unread)?;
                let (request, three) = authentication::step3(two, dh).map_err(failed)?;
                keying.step = Some(Step::Three(three));
                request.to_bytes()
            }
            Some(Step::Three(three)) => {
                let made =
                    tl::enums::SetClientDhParamsAnswer::from_bytes(&answer).map_err(unread)?;
                let finished = authentication::create_key(three, made).map_err(failed)?;
                let mtp = Encrypted::build()
                    .time_offset(finished.time_offset)
                    .first_salt(finished.first_salt)
                    .finish(finished.auth_key);
                self.stage = Stage::Ready(Box::new(mtp));
                return Ok(vec![Event::Keyed(Box::new(finished.auth_key))]);
            }
            None => return Err("no step".to_owned()),
        };
        keying.post = Some(post_plain(net, url, &mut keying.plain, &request)?);
        Ok(Vec::new())
    }
}

/// `request` posted unsealed, as the key's exchanges are.
fn post_plain(
    net: &mut impl Net,
    url: &str,
    plain: &mut Plain,
    request: &[u8],
) -> Result<u32, String> {
    let mut buffer = DequeBuffer::with_capacity(0, 0);
    plain.push(&mut buffer, request);
    plain.finalize(&mut buffer);
    net.post(url, buffer.as_ref().to_vec())
}

/// The body of an unsealed answer.
fn plain_body(plain: &mut Plain, body: &mut [u8]) -> Result<Vec<u8>, String> {
    match plain.deserialize(body).map_err(|why| format!("{why:?}"))?.pop() {
        Some(Deserialization::RpcResult(result)) => Ok(result.body),
        other => Err(format!("{other:?}")),
    }
}
