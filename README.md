# Telegram (unofficial)

An experimental Telegram client: a Bek OS app, written in Rust with Bek
UI's widgets. Telegram did not make it. It talks to Telegram's servers
only, over Telegram's own protocol (MTProto, through the
[grammers](https://codeberg.org/Lonami/grammers) crates). It posts to the
servers' HTTPS addresses (`https://venus.web.telegram.org/apiw1` and the
rest), the only way an app reaches the network on Bek: `fetch`, to the
origins its manifest lists.

What it does, for now:

- **The API key.** On its first start it asks for an API ID and hash of
  the person's own, from my.telegram.org → API development tools. Telegram
  asks every client for one; the app carries none.
- **Signing in.** A phone number, then the code Telegram sends, the
  password of two-step verification when the account has one (SRP: the
  password itself never leaves the device), or a new account's name. A
  number that lives on another data center is sent there (`PHONE_MIGRATE`).
- **The chats.** The last 50, each with its picture (a letter on a color),
  its name, its last message, when, and how many are unread. Saved
  Messages is the account's own chat.
- **A chat.** Its last 50 messages as bubbles, who sent each in a group.
  Text is shown; a photo, a video, a voice message, a file, a sticker, a
  place, a contact or a poll says what it is. Opening a chat reads it.
- **Sending text.** Shown at once, faint until the server has it.
- **Updates.** While signed in, one post is always held open by the
  server (`http_wait`, 25 seconds); what comes reloads the chats and the
  chat open.
- **Signing out**, after asking.

It keeps the API key and the account's authorization key in its storage,
on the device. Whoever reads that storage can use the account: it is not
sealed. Media, calls, groups' admin, search and the rest are not its yet.
Its words are in English, Uzbek and Russian.

Test numbers (`99966XYYYY`) sign in on Telegram's test servers, DC X.

| Path | What |
| --- | --- |
| `src/lib.rs` | The app: its screens, what it keeps, what the client tells it |
| `src/act.rs` | What a person's acts do |
| `src/client.rs`, `src/client/answers.rs` | The account: requests, answers, refusals, the password's proof |
| `src/link.rs`, `src/link/ready.rs` | One data center's connection: the key made, requests sealed and posted, updates held open |
| `src/dc.rs` | The data centers' addresses |
| `src/net.rs` | Posts through the phone's `fetch` |
| `src/model.rs` | Chats, messages, names, from Telegram's answers |
| `src/session.rs` | What is kept between runs |
| `src/when.rs` | A message's time as shown |
| `src/view/` | The doors, the chats, a chat |
| `tests/` | Headless tests: the API key and the number checked; Uzbek, dark |

## Build and test

```sh
bek-app build                  # target/bek/unofficial-telegram.wasm
bek-app preview                # on this computer, as the phone shows it
cargo test                     # the unit tests
cargo test -- --ignored        # against Telegram's test servers, from this computer
bek-app test                   # the headless tests
bek-app lint                   # the rules every Bek OS app keeps
```
