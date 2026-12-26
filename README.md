# whatsup-rs

A native WhatsApp client written in Rust. The UI is drawn with iced and the protocol comes from [whatsapp-rust](https://github.com/oxidezap/whatsapp-rust). There is no browser or webview inside.

This is not made by WhatsApp and it breaks their terms of service. They can ban accounts that use it. Link a number you can afford to lose, and don't use it for bots or bulk messages.

## What works

- linking with a QR code. linking the same number again keeps your chats and fills in what is missing, another number starts empty
- private and group chats, with the history your phone sends when you link
- text, photos, videos, voice messages, sounds and documents, in both directions
- videos play inside the app, GIFs in the chat, voice messages with 1.5x and 2x speed
- stickers, also animated ones
- replies, forwards, reactions, stars, pins, edits and deletes, with a right click or the bar above a message
- an emoji picker, pasted pictures and dropped files
- new chats, new contacts and new groups
- pinned, archived, muted and marked chats, export, clear, delete, block and report
- typing, online and last seen
- disappearing messages, which also disappear here
- read receipts, following the setting on your account
- desktop notifications, a click opens the chat
- light and dark

Vector stickers are a still picture, and polls show up as text. View once messages can only be opened on your phone, nothing of them is stored. There are no calls, status, channels or communities.

It runs on Linux with Wayland. There is code for Windows too, but nobody has tried it yet.

Enter sends, shift+enter starts a new line.

## Running it

On NixOS:

```sh
nix-build
./result/bin/whatsup-rs
```

As a flake, `github:MystiaFin/Whatsup-rs` has it as `packages.x86_64-linux.default`.

To build it here and get it among the apps, also after every change:

```sh
./install.sh
```

Anywhere else, with Rust 1.95 or newer:

```sh
cargo run --release
```

## Where things are

`app.rs` holds the state and reacts to messages. `view/` draws it. `whatsapp/` runs the connection and writes what it receives to `store/`, then tells the app to read the store again.

Your data is in `~/.local/share/whatsup-rs`. `session.db` has the login keys, `chats.db` has the messages and `media/` has the photos and other files. Nothing in there is encrypted, so don't copy it around.

Set `RUST_LOG=info` to see what the connection is doing.
