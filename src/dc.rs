//! Telegram's data centers, as a page reaches them: over HTTPS, at each
//! one's own address on web.telegram.org. Test numbers (`99966XYYYY`) live
//! on the test servers, DC X of them.

/// The names of the data centers' addresses, the first's first.
const NAMES: [&str; 5] = ["pluto", "venus", "aurora", "vesta", "flora"];

/// Where a new account is asked about: the second, as Telegram's own
/// apps begin.
pub const FIRST: Dc = Dc { id: 2, test: false };

/// A data center: its number, and whether it is one of the test servers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dc {
    pub id: i32,
    pub test: bool,
}

impl Dc {
    /// Where its API is posted to.
    #[must_use]
    pub fn url(self) -> String {
        let index = usize::try_from(self.id - 1).unwrap_or(0).min(NAMES.len() - 1);
        let path = if self.test { "apiw_test1" } else { "apiw1" };
        format!("https://{}.web.telegram.org/{path}", NAMES[index])
    }

    /// Another data center of the same servers, test or not.
    #[must_use]
    pub fn moved_to(self, id: i32) -> Self {
        Self { id, ..self }
    }

    /// Where `phone` signs in: a test number's test server, else the first.
    #[must_use]
    pub fn for_phone(phone: &str) -> Self {
        let digits: Vec<u32> = phone.chars().filter_map(|c| c.to_digit(10)).collect();
        let test = digits.len() == 10 && digits.starts_with(&[9, 9, 9, 6, 6]);
        match digits.get(5) {
            Some(&id @ 1..=3) if test => Self { id: id.cast_signed(), test: true },
            _ => FIRST,
        }
    }
}

/// The data center an error such as `PHONE_MIGRATE_4` sends a request to.
#[must_use]
pub fn migrated(message: &str) -> Option<i32> {
    let (kind, number) = message.rsplit_once('_')?;
    kind.ends_with("_MIGRATE").then(|| number.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_data_center_has_its_address() {
        assert_eq!(FIRST.url(), "https://venus.web.telegram.org/apiw1");
        let test = Dc { id: 1, test: true };
        assert_eq!(test.url(), "https://pluto.web.telegram.org/apiw_test1");
        assert_eq!(FIRST.moved_to(5).url(), "https://flora.web.telegram.org/apiw1");
    }

    #[test]
    fn a_test_number_signs_in_on_its_test_server() {
        assert_eq!(Dc::for_phone("+999 66 3 1234"), Dc { id: 3, test: true });
        assert_eq!(Dc::for_phone("+998901234567"), FIRST);
        assert_eq!(Dc::for_phone("9996641234"), FIRST, "no fourth test server");
    }

    #[test]
    fn a_migration_names_its_data_center() {
        assert_eq!(migrated("PHONE_MIGRATE_4"), Some(4));
        assert_eq!(migrated("USER_MIGRATE_1"), Some(1));
        assert_eq!(migrated("PHONE_CODE_INVALID"), None);
    }
}
