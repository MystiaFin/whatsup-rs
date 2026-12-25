use whatsapp_rust::prelude::wa;

use wa::hydrated_template_button::HydratedButton;
use wa::message::buttons_response_message::Response;
use wa::message::call_log_message::CallOutcome;
use wa::message::template_message::Format;

// words for kinds the app has no view for yet, none when there are no words either
pub fn describe(message: &wa::Message) -> Option<String> {
    describe_file(message)
        .or_else(|| describe_card(message))
        .or_else(|| describe_business(message))
        .or_else(|| describe_pressed_button(message))
}

fn describe_file(message: &wa::Message) -> Option<String> {
    if let Some(video) = message.video_message.as_option() {
        let label = if video.gif_playback == Some(true) {
            "[GIF]"
        } else {
            "[video]"
        };

        return Some(add_caption(label, video.caption.as_deref()));
    }

    if message.ptv_message.is_set() {
        return Some(String::from("[video message]"));
    }

    if let Some(document) = message.document_message.as_option() {
        let name = document.file_name.as_deref().unwrap_or("unnamed");
        let label = label("document", Some(name));

        return Some(add_caption(&label, document.caption.as_deref()));
    }

    if let Some(audio) = message.audio_message.as_option() {
        let is_voice_message = audio.ptt == Some(true);
        let label = if is_voice_message {
            "[voice message]"
        } else {
            "[audio]"
        };

        return Some(String::from(label));
    }

    let sticker_pack = message.sticker_pack_message.as_option()?;

    Some(label("sticker pack", sticker_pack.name.as_deref()))
}

fn describe_card(message: &wa::Message) -> Option<String> {
    if let Some(place) = message.location_message.as_option() {
        let name = place.name.as_deref().or(place.address.as_deref());

        return Some(label("location", name));
    }

    if let Some(place) = message.live_location_message.as_option() {
        return Some(add_caption("[live location]", place.caption.as_deref()));
    }

    if let Some(contact) = message.contact_message.as_option() {
        return Some(label("contact", contact.display_name.as_deref()));
    }

    if let Some(list) = message.contacts_array_message.as_option() {
        let names: Vec<&str> = list
            .contacts
            .iter()
            .filter_map(|contact| contact.display_name.as_deref())
            .collect();

        return Some(label("contacts", Some(&names.join(", "))));
    }

    if let Some(poll) = find_poll(message) {
        return Some(describe_poll(poll));
    }

    if let Some(event) = message.event_message.as_option() {
        return Some(describe_event(event));
    }

    if let Some(invite) = message.group_invite_message.as_option() {
        let label = label("invitation to a group", invite.group_name.as_deref());

        return Some(add_caption(&label, invite.caption.as_deref()));
    }

    let call = message.call_log_messsage.as_option()?;

    Some(describe_call(call))
}

// the same thing under several names, one for each time WhatsApp changed it
fn find_poll(message: &wa::Message) -> Option<&wa::message::PollCreationMessage> {
    let versions = [
        &message.poll_creation_message,
        &message.poll_creation_message_v2,
        &message.poll_creation_message_v3,
        &message.poll_creation_message_v5,
        &message.poll_creation_message_v6,
    ];

    versions.into_iter().find_map(|poll| poll.as_option())
}

fn describe_poll(poll: &wa::message::PollCreationMessage) -> String {
    let mut lines = vec![format!("Poll: {}", poll.name.as_deref().unwrap_or_default())];

    for option in &poll.options {
        if let Some(name) = &option.option_name {
            lines.push(format!("• {name}"));
        }
    }

    lines.join("\n")
}

fn describe_event(event: &wa::message::EventMessage) -> String {
    let mut lines = vec![format!("Event: {}", event.name.as_deref().unwrap_or_default())];

    if event.is_canceled == Some(true) {
        lines.push(String::from("Canceled"));
    }

    lines.extend(event.start_time.and_then(format_start));
    lines.extend(event.description.clone());

    join_lines(lines)
}

// none for a time outside of what a calendar has
fn format_start(unix_seconds: i64) -> Option<String> {
    let start = chrono::DateTime::from_timestamp(unix_seconds, 0)?;
    let local_start = start.with_timezone(&chrono::Local);

    Some(local_start.format("%d/%m/%Y %H:%M").to_string())
}

fn describe_call(call: &wa::message::CallLogMessage) -> String {
    let kind = if call.is_video == Some(true) {
        "video call"
    } else {
        "voice call"
    };

    let was_answered = matches!(
        call.call_outcome,
        Some(CallOutcome::CONNECTED | CallOutcome::ACCEPTED_ELSEWHERE | CallOutcome::ONGOING)
    );

    if was_answered {
        return format!("[{kind}]");
    }

    format!("[missed {kind}]")
}

// the buttons only work on the phone, their names are still part of what was said
fn describe_business(message: &wa::Message) -> Option<String> {
    if let Some(template) = message.template_message.as_option() {
        return describe_template(template);
    }

    if let Some(message) = message.buttons_message.as_option() {
        let mut lines = Vec::new();

        lines.extend(message.content_text.clone());
        lines.extend(message.footer_text.clone());

        for button in &message.buttons {
            let name = button.button_text.as_option();

            lines.extend(name.and_then(|name| format_button(&name.display_text)));
        }

        return none_if_empty(join_lines(lines));
    }

    if let Some(list) = message.list_message.as_option() {
        let mut lines = Vec::new();

        lines.extend(list.title.clone());
        lines.extend(list.description.clone());
        lines.extend(list.footer_text.clone());
        lines.extend(format_button(&list.button_text));

        return none_if_empty(join_lines(lines));
    }

    if let Some(message) = message.interactive_message.as_option() {
        return describe_interactive(message);
    }

    if let Some(product) = message.product_message.as_option() {
        let details = product.product.as_option();
        let title = details.and_then(|details| details.title.as_deref());

        return Some(add_caption(&label("product", title), product.body.as_deref()));
    }

    let order = message.order_message.as_option()?;
    let label = label("order", order.order_title.as_deref());

    Some(add_caption(&label, order.message.as_deref()))
}

fn describe_template(template: &wa::message::TemplateMessage) -> Option<String> {
    let words = match &template.format {
        Some(Format::HydratedFourRowTemplate(words)) => words,
        Some(Format::InteractiveMessageTemplate(message)) => {
            return describe_interactive(message);
        }
        _ => template.hydrated_template.as_option()?,
    };

    let mut lines = Vec::new();

    lines.extend(words.hydrated_content_text.clone());
    lines.extend(words.hydrated_footer_text.clone());

    for button in &words.hydrated_buttons {
        let name = match &button.hydrated_button {
            Some(HydratedButton::QuickReplyButton(button)) => &button.display_text,
            Some(HydratedButton::UrlButton(button)) => &button.display_text,
            Some(HydratedButton::CallButton(button)) => &button.display_text,
            _ => continue,
        };

        lines.extend(format_button(name));
    }

    none_if_empty(join_lines(lines))
}

fn describe_interactive(message: &wa::message::InteractiveMessage) -> Option<String> {
    let mut lines = Vec::new();

    if let Some(header) = message.header.as_option() {
        lines.extend(header.title.clone());
    }

    if let Some(body) = message.body.as_option() {
        lines.extend(body.text.clone());
    }

    if let Some(footer) = message.footer.as_option() {
        lines.extend(footer.text.clone());
    }

    none_if_empty(join_lines(lines))
}

// the answer someone gave with a button of a business message
fn describe_pressed_button(message: &wa::Message) -> Option<String> {
    if let Some(answer) = message.buttons_response_message.as_option() {
        return match &answer.response {
            Some(Response::SelectedDisplayText(text)) => Some(text.clone()),
            _ => None,
        };
    }

    if let Some(answer) = message.template_button_reply_message.as_option() {
        return answer.selected_display_text.clone();
    }

    if let Some(answer) = message.list_response_message.as_option() {
        return answer.title.clone();
    }

    let answer = message.interactive_response_message.as_option()?;
    let body = answer.body.as_option()?;

    body.text.clone()
}

fn label(kind: &str, name: Option<&str>) -> String {
    match name {
        Some(name) if !name.is_empty() => format!("[{kind}: {name}]"),
        _ => format!("[{kind}]"),
    }
}

fn add_caption(label: &str, caption: Option<&str>) -> String {
    match caption {
        Some(caption) if !caption.is_empty() => format!("{label} {caption}"),
        _ => String::from(label),
    }
}

fn format_button(name: &Option<String>) -> Option<String> {
    let name = name.as_ref()?;

    Some(format!("[{name}]"))
}

fn join_lines(mut lines: Vec<String>) -> String {
    lines.retain(|line| !line.is_empty());

    lines.join("\n")
}

fn none_if_empty(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}
