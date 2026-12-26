# wa-iced

A native WhatsApp client for Linux with Wayland, written in Rust. The UI is drawn with iced and the protocol comes from [whatsapp-rust](https://github.com/oxidezap/whatsapp-rust). There is no browser or webview inside.

This is not made by WhatsApp and it breaks their terms of service. They can ban accounts that use it. Link a number you can afford to lose, and don't use it for bots or bulk messages.

## What works

- linking with a QR code. linking the same number again keeps your chats and fills in what is missing, another number starts empty
- private and group chats, with the history your phone sends when you link
- sending and receiving text and photos
- stickers, also animated ones
- profile pictures
- replies, forwards, reactions, stars, edits and deletes, with a right click on a message
- a photo viewer inside the app
- older messages, asked from your phone when you are at the start of a chat
- pinned, archived and marked chats, as set on your phone
- disappearing messages, which also disappear here
- read receipts, following the setting on your account
- desktop notifications, except for muted chats

Videos, voice messages, documents, polls and the like show up as text for now, and vector stickers as a still picture. View once messages can only be opened on your phone, nothing of them is stored. Calls are not there yet, and pinned and archived chats can only be changed on your phone.

Enter sends, shift+enter starts a new line.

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

Your data is in `~/.local/share/wa-iced`. `session.db` has the login keys, `chats.db` has the messages and `media/` has the photos. Nothing in there is encrypted, so don't copy it around.

Set `RUST_LOG=info` to see what the connection is doing.
