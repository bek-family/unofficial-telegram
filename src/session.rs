//! What is kept between runs, in the app's storage: the API's key the
//! person gave, and, once signed in, the account's data center and its
//! authorization key.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bek_sdk::bek::host::host_api;
use serde::{Deserialize, Serialize};

use crate::dc::Dc;

/// The storage's key for it.
const KEY: &str = "session";

/// Everything kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub api_id: i32,
    pub api_hash: String,
    pub account: Option<Account>,
}

/// An account signed in: where it lives, the key it signed in with, who.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub dc: i32,
    pub test: bool,
    /// Its 256-byte authorization key, in Base64.
    pub key: String,
    pub user: i64,
}

impl Account {
    /// An account of `user` on `dc`, with `key`.
    #[must_use]
    pub fn new(dc: Dc, key: &[u8; 256], user: i64) -> Self {
        Self { dc: dc.id, test: dc.test, key: STANDARD.encode(key), user }
    }

    #[must_use]
    pub fn dc(&self) -> Dc {
        Dc { id: self.dc, test: self.test }
    }

    /// Its key; none for one unreadable.
    #[must_use]
    pub fn key(&self) -> Option<[u8; 256]> {
        STANDARD.decode(&self.key).ok()?.try_into().ok()
    }
}

/// What was kept; none before the API's key was given.
#[must_use]
pub fn load() -> Option<Saved> {
    host_api::storage_get(KEY).and_then(|json| serde_json::from_str(&json).ok())
}

/// `saved` kept.
///
/// # Errors
/// The storage's refusal: it is full.
pub fn save(saved: &Saved) -> Result<(), String> {
    let json = serde_json::to_string(saved).map_err(|why| why.to_string())?;
    host_api::storage_set(KEY, &json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_keeps_its_key() {
        let key = [7u8; 256];
        let account = Account::new(Dc { id: 4, test: false }, &key, 42);
        assert_eq!(account.key(), Some(key));
        assert_eq!(account.dc(), Dc { id: 4, test: false });
        let json = serde_json::to_string(&Saved {
            api_id: 1,
            api_hash: "h".into(),
            account: Some(account.clone()),
        });
        let read: Saved = serde_json::from_str(&json.unwrap()).unwrap();
        assert_eq!(read.account, Some(account));
    }
}
