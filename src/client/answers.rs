//! The server's answers taken in: a code sent, an account signed in, the
//! password's parameters, the chats, a chat's messages; and its refusals,
//! told as problems. The password's proof, and a message to send.

use grammers_tl_types::{self as tl, Deserializable};

use super::{Client, News, Problem, Tag};
use crate::dc::{self, Dc};
use crate::link::{Answer, Refusal};
use crate::model;
use crate::net::Net;
use crate::session::Account;

impl<N: Net> Client<N> {
    pub(super) fn answered(&mut self, tag: Tag, answer: Answer) -> Option<News> {
        let body = match answer {
            Ok(body) => body,
            Err(refusal) => return self.refused(tag, &refusal),
        };
        match tag {
            Tag::SendCode => self.code_sent(&body),
            Tag::SignIn | Tag::SignUp | Tag::CheckPassword => self.authorized(&body),
            Tag::Password => self.password_asked(&body),
            Tag::State | Tag::Read => None,
            Tag::Chats => {
                self.loading_chats = false;
                if std::mem::take(&mut self.chats_again) {
                    self.load_chats();
                }
                let dialogs = tl::enums::messages::Dialogs::from_bytes(&body).ok()?;
                Some(News::Chats(model::dialogs(dialogs, &mut self.peers)))
            }
            Tag::History(peer) => {
                let messages = tl::enums::messages::Messages::from_bytes(&body).ok()?;
                Some(News::History(peer, model::history(messages, &mut self.peers)))
            }
            Tag::Send(peer) => Some(News::Sent(peer)),
            Tag::LogOut => Some(News::LoggedOut),
        }
    }

    fn code_sent(&mut self, body: &[u8]) -> Option<News> {
        match tl::enums::auth::SentCode::from_bytes(body).ok()? {
            tl::enums::auth::SentCode::Code(sent) => {
                self.code_hash = sent.phone_code_hash;
                Some(News::CodeSent)
            }
            tl::enums::auth::SentCode::Success(success) => {
                Some(self.signed_in_as(success.authorization))
            }
            tl::enums::auth::SentCode::PaymentRequired(_) => {
                Some(News::Problem(Problem::Other("PAYMENT_REQUIRED".to_owned())))
            }
        }
    }

    fn authorized(&mut self, body: &[u8]) -> Option<News> {
        let authorization = tl::enums::auth::Authorization::from_bytes(body).ok()?;
        Some(self.signed_in_as(authorization))
    }

    fn signed_in_as(&mut self, authorization: tl::enums::auth::Authorization) -> News {
        let tl::enums::auth::Authorization::Authorization(authorization) = authorization else {
            return News::NeedName;
        };
        let tl::enums::User::User(user) = &authorization.user else {
            return News::Problem(Problem::Other("USER_EMPTY".to_owned()));
        };
        let (Some(link), Some(key)) = (self.link.as_mut(), self.key) else {
            return News::Problem(Problem::Other("NO_KEY".to_owned()));
        };
        link.listening = true;
        let account = Account::new(link.dc(), &key, user.id);
        self.peers.take(std::slice::from_ref(&authorization.user), &[]);
        self.password = None;
        self.call(Tag::State, &tl::functions::updates::GetState {});
        News::SignedIn(account)
    }

    fn password_asked(&mut self, body: &[u8]) -> Option<News> {
        let tl::enums::account::Password::Password(password) =
            tl::enums::account::Password::from_bytes(body).ok()?;
        let hint = password.hint.clone().unwrap_or_default();
        self.password = Some(Box::new(password));
        Some(News::NeedPassword(hint))
    }

    /// A refusal: the password asked for, a code asked at the data center
    /// the phone lives in, or a problem told.
    fn refused(&mut self, tag: Tag, refusal: &Refusal) -> Option<News> {
        if tag == Tag::Chats {
            self.loading_chats = false;
        }
        let message = refusal.message.as_str();
        if message == "SESSION_PASSWORD_NEEDED" {
            self.call(Tag::Password, &tl::functions::account::GetPassword {});
            return None;
        }
        if let (Tag::SendCode, Some(id)) = (tag, dc::migrated(message)) {
            let dc =
                self.link.as_ref().map_or(Dc { id, test: false }, |link| link.dc().moved_to(id));
            self.connect(dc);
            self.ask_code();
            return None;
        }
        Some(News::Problem(problem(refusal)))
    }
}

/// The problem a refusal tells.
fn problem(refusal: &Refusal) -> Problem {
    let message = refusal.message.as_str();
    if let Some(seconds) = message.strip_prefix("FLOOD_WAIT_").and_then(|n| n.parse().ok()) {
        return Problem::Flood(seconds);
    }
    match message {
        "PHONE_NUMBER_INVALID" | "PHONE_NUMBER_BANNED" | "PHONE_NUMBER_FLOOD" => Problem::Phone,
        "PHONE_CODE_INVALID" | "PHONE_CODE_EMPTY" => Problem::Code,
        "PHONE_CODE_EXPIRED" => Problem::CodeExpired,
        "PASSWORD_HASH_INVALID" => Problem::Password,
        "FIRSTNAME_INVALID" | "LASTNAME_INVALID" => Problem::Name,
        "API_ID_INVALID" | "API_ID_PUBLISHED_FLOOD" => Problem::Keys,
        _ if refusal.code == 401 => Problem::Gone,
        _ => Problem::Other(format!("{} {message}", refusal.code)),
    }
}

/// The proof of the account's password Telegram checks (SRP), with a
/// random half of the device's; none for parameters it does not know.
pub(super) fn proof(
    password: &tl::types::account::Password,
    typed: &str,
) -> Option<tl::enums::InputCheckPasswordSrp> {
    let Some(tl::enums::PasswordKdfAlgo::Sha256Sha256Pbkdf2Hmacsha512iter100000Sha256ModPow(algo)) =
        &password.current_algo
    else {
        return None;
    };
    let (Some(srp_b), Some(srp_id)) = (password.srp_b.clone(), password.srp_id) else {
        return None;
    };
    let mut random = vec![0u8; 256];
    getrandom::fill(&mut random).ok()?;
    let (m1, g_a) = grammers_crypto::two_factor_auth::calculate_2fa(
        &algo.salt1,
        &algo.salt2,
        &algo.p,
        &algo.g,
        srp_b,
        random,
        typed,
    );
    let checked = tl::types::InputCheckPasswordSrp { srp_id, a: g_a.to_vec(), m1: m1.to_vec() };
    Some(tl::enums::InputCheckPasswordSrp::Srp(checked))
}

/// `text` as a message to `peer`, its random number its own.
pub(super) fn message(
    peer: tl::enums::InputPeer,
    text: &str,
) -> tl::functions::messages::SendMessage {
    let mut random = [0u8; 8];
    let _ = getrandom::fill(&mut random);
    tl::functions::messages::SendMessage {
        no_webpage: false,
        silent: false,
        background: false,
        clear_draft: true,
        noforwards: false,
        update_stickersets_order: false,
        invert_media: false,
        allow_paid_floodskip: false,
        peer,
        reply_to: None,
        message: text.to_owned(),
        random_id: i64::from_le_bytes(random),
        reply_markup: None,
        entities: None,
        schedule_date: None,
        schedule_repeat_period: None,
        send_as: None,
        quick_reply_shortcut: None,
        effect: None,
        allow_paid_stars: None,
        suggested_post: None,
        rich_message: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(code: i32, message: &str) -> Refusal {
        Refusal { code, message: message.to_owned() }
    }

    #[test]
    fn a_refusal_tells_its_problem() {
        assert_eq!(problem(&refusal(420, "FLOOD_WAIT_37")), Problem::Flood(37));
        assert_eq!(problem(&refusal(400, "PHONE_CODE_INVALID")), Problem::Code);
        assert_eq!(problem(&refusal(401, "AUTH_KEY_UNREGISTERED")), Problem::Gone);
        assert_eq!(problem(&refusal(400, "API_ID_INVALID")), Problem::Keys);
        assert_eq!(
            problem(&refusal(400, "CHAT_WRITE_FORBIDDEN")),
            Problem::Other("400 CHAT_WRITE_FORBIDDEN".into())
        );
    }
}
