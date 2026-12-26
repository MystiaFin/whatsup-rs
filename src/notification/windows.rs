use iced::futures::channel::mpsc::Sender;
use notify_rust::{Notification, NotificationResponse};
use tokio::sync::mpsc;

use super::{Notice, Order, Press};

pub async fn serve(
    mut orders: mpsc::Receiver<Order>,
    presses: Sender<Press>,
) -> Result<(), std::convert::Infallible> {
    while let Some(order) = orders.recv().await {
        match order {
            Order::Show(notice) => {
                let presses = presses.clone();

                // each one waits for its click until it leaves the screen
                std::thread::spawn(move || show(notice, presses));
            }
            // windows takes them away by itself, the library cannot
            Order::Close(_) => {}
        }
    }

    Ok(())
}

fn show(notice: Notice, mut presses: Sender<Press>) {
    let mut notification = Notification::new();
    notification.summary(&notice.title).body(&notice.body);

    if let Some(picture) = &notice.picture {
        notification.image_path(&picture.to_string_lossy());
    }

    let chat = notice.chat;
    let result = notification.show().and_then(|shown| {
        shown.wait_for_response(|response: &NotificationResponse| {
            if matches!(response, NotificationResponse::Default) {
                let _ = presses.try_send(Press { chat, token: None });
            }
        })
    });

    if let Err(error) = result {
        log::warn!("failed to show a notification: {error}");
    }
}
