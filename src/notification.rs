use notify_rust::Notification;

const LONGEST_BODY: usize = 200;

pub fn show(title: String, body: String) {
    // the notification call waits on the desktop, keep it off the ui thread
    tokio::task::spawn_blocking(move || {
        let short_body: String = body.chars().take(LONGEST_BODY).collect();

        let result = Notification::new()
            .appname("wa-iced")
            .summary(&title)
            .body(&escape_markup(&short_body))
            .show();

        if let Err(error) = result {
            log::warn!("failed to show notification: {error}");
        }
    });
}

/// Linux notification daemons read the body as markup.
#[cfg(target_os = "linux")]
fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(not(target_os = "linux"))]
fn escape_markup(text: &str) -> String {
    text.to_string()
}
