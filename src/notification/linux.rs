use std::collections::HashMap;

use iced::futures::channel::mpsc::Sender;
use iced::futures::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use zbus::zvariant::Value;

use super::{Notice, Order, Press};

// what a click on the notification itself is called
const PRESSED: &str = "default";
const DESKTOP_DECIDES: i32 = -1;

#[zbus::proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications",
    gen_blocking = false
)]
trait Notifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, Value<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;

    fn close_notification(&self, id: u32) -> zbus::Result<()>;

    #[zbus(signal)]
    fn action_invoked(&self, id: u32, action_key: String) -> zbus::Result<()>;

    // arrives before the one above, not every desktop sends it
    #[zbus(signal)]
    fn activation_token(&self, id: u32, activation_token: String) -> zbus::Result<()>;

    #[zbus(signal)]
    fn notification_closed(&self, id: u32, reason: u32) -> zbus::Result<()>;
}

pub async fn serve(
    mut orders: mpsc::Receiver<Order>,
    mut presses: Sender<Press>,
) -> zbus::Result<()> {
    let session = zbus::Connection::session().await?;
    let desktop = NotificationsProxy::new(&session).await?;

    let mut pressed = desktop.receive_action_invoked().await?.fuse();
    let mut tokens = desktop.receive_activation_token().await?.fuse();
    let mut closed = desktop.receive_notification_closed().await?.fuse();

    // the id of the notification of each chat
    let mut shown: HashMap<String, u32> = HashMap::new();
    let mut last_token: Option<(u32, String)> = None;

    loop {
        // in this order, a token belongs to the press that follows
        tokio::select! {
            biased;

            Some(signal) = tokens.next() => {
                if let Ok(token) = signal.args() {
                    last_token = Some((token.id, token.activation_token));
                }
            }
            Some(signal) = pressed.next() => {
                let Ok(press) = signal.args() else {
                    continue;
                };

                // other programs have notifications too
                let Some(chat) = chat_of(&shown, press.id) else {
                    continue;
                };

                if press.action_key != PRESSED {
                    continue;
                }

                let token = last_token.take().filter(|(id, _)| *id == press.id);
                let press = Press {
                    chat,
                    token: token.map(|(_, token)| token),
                };
                let _ = presses.send(press).await;
            }
            Some(signal) = closed.next() => {
                if let Ok(closed) = signal.args()
                    && let Some(chat) = chat_of(&shown, closed.id)
                {
                    shown.remove(&chat);
                }
            }
            order = orders.recv() => match order {
                None => return Ok(()),
                Some(Order::Show(notice)) => {
                    let replaced = shown.get(&notice.chat).copied().unwrap_or_default();

                    match show(&desktop, &notice, replaced).await {
                        Ok(id) => {
                            shown.insert(notice.chat, id);
                        }
                        Err(error) => log::warn!("failed to show a notification: {error}"),
                    }
                }
                Some(Order::Close(chat)) => {
                    if let Some(id) = shown.remove(&chat)
                        && let Err(error) = desktop.close_notification(id).await
                    {
                        // the user can have closed it in the same moment
                        log::info!("failed to close a notification: {error}");
                    }
                }
            },
        }
    }
}

fn chat_of(shown: &HashMap<String, u32>, id: u32) -> Option<String> {
    shown
        .iter()
        .find(|(_, shown_id)| **shown_id == id)
        .map(|(chat, _)| chat.clone())
}

async fn show(
    desktop: &NotificationsProxy<'_>,
    notice: &Notice,
    replaced: u32,
) -> zbus::Result<u32> {
    let mut hints = HashMap::from([
        ("category", Value::from("im.received")),
        ("sound-name", Value::from("message-new-instant")),
    ]);

    if let Some(picture) = &notice.picture {
        hints.insert("image-path", Value::from(picture.to_string_lossy().into_owned()));
    }

    desktop
        .notify(
            "whatsup-rs",
            replaced,
            "",
            &notice.title,
            &escape_markup(&notice.body),
            &[PRESSED, "Open"],
            hints,
            DESKTOP_DECIDES,
        )
        .await
}

// the desktop reads the body as markup
fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
