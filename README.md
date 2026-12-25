# wa-iced

A native WhatsApp client for Linux with Wayland, written in Rust. The UI is drawn with iced and the protocol comes from [whatsapp-rust](https://github.com/oxidezap/whatsapp-rust). There is no browser or webview inside.

This is not made by WhatsApp and it breaks their terms of service. They can ban accounts that use it. Link a number you can afford to lose, and don't use it for bots or bulk messages.

## What works

- linking with a QR code
- private and group chats, with the history your phone sends when you link
- sending and receiving text and photos
- stickers, also animated ones
- profile pictures
- reactions, edits, stars and deletes made on other devices
- stickers and other parts of old messages that an earlier version did not store, asked from your phone when you open the chat
- pinned, archived and marked chats, as set on your phone
- disappearing messages, which also disappear here
- read receipts, following the setting on your account
- desktop notifications, except for muted chats

Videos, voice messages, documents, polls and the like show up as text for now, and vector stickers as a still picture. View once messages can only be opened on your phone, nothing of them is stored. Calls and replies are not there yet, and reactions, stars, pins and the archive can only be changed on your phone.

Enter sends, shift+enter starts a new line, and right clicking a message copies it.

## Running it

On NixOS:

```sh
nix-build
./result/bin/wa-iced
```

To install it with home-manager, add this to `home.packages`:

```nix
(pkgs.callPackage ./wa-iced/package.nix { })
```

Anywhere else, with Rust 1.95 or newer:

```sh
cargo run --release
```

## Where things are

`app.rs` holds the state and reacts to messages. `view/` draws it. `whatsapp/` runs the connection and writes what it receives to `store/`, then tells the app to read the store again.

Your data is in `~/.local/share/wa-iced`. `session.db` has the login keys, `chats.db` has the messages and `media/` has the photos. Nothing in there is encrypted, so don't copy it around.

Set `RUST_LOG=info` to see what the connection is doing.
