use iced::widget::{button, column, container, row};
use iced::{Center, Element, padding};

use super::super::ellipsis::ellipsis;
use super::super::icon::{Icon, icon};
use super::super::style::{self, Pick};
use crate::app::{App, CallMessage, Message};
use crate::store;

const WIDTH: f32 = 230.0;
const SIGN: f32 = 40.0;

// what stands in the bubble of a call
pub struct CallWords {
    pub title: String,
    pub details: Option<String>,
    pub is_missed: bool,
}

pub fn view<'a>(app: &App, chat: &str, message: &'a store::Message) -> Element<'a, Message> {
    let CallWords { title, details, is_missed } = words(&message.text, message.from_me, message.facts.seconds);
    let is_video = message.text.contains("ideo");
    let color: Pick = if is_missed { |colors| colors.danger } else { |colors| colors.secondary };
    let shape = if is_video { Icon::Video } else { Icon::Call };
    let sign = container(icon(shape, 20.0, color)).center(SIGN).style(style::call_sign);

    // the others say nothing about a click, so nobody is called by accident
    let can_call_back = is_missed && !is_video && app.can_call(chat);
    let details = if can_call_back { Some(String::from("Tap to call back")) } else { details };
    let details = details.map(|details| ellipsis(details, 12.5, |colors| colors.secondary));
    let words = column![ellipsis(title, 14.5, |colors| colors.text)].push(details).spacing(2);

    // the time stands below the words
    let line = row![sign, words].spacing(10).align_y(Center);

    button(line)
        .width(WIDTH)
        .padding(padding::all(6).bottom(16))
        .style(style::bare_button)
        .on_press_maybe(can_call_back.then(|| Message::Call(CallMessage::Start(String::from(chat)))))
        .into()
}

// the stored text does not know who called
pub fn words(text: &str, from_me: bool, seconds: Option<u32>) -> CallWords {
    let kind = if text.contains("ideo") { "Video call" } else { "Voice call" };
    let was_missed = text.starts_with("Missed");
    let was_declined = text.starts_with("Declined");
    let is_missed = was_missed && !from_me;

    let details = match seconds.filter(|seconds| *seconds > 0) {
        Some(seconds) => Some(length_in_words(seconds)),
        None if from_me && (was_missed || was_declined) => Some(String::from("No answer")),
        None if was_declined => Some(String::from("Declined")),
        None => None,
    };

    CallWords {
        title: String::from(if is_missed { text } else { kind }),
        details,
        is_missed,
    }
}

pub fn length_in_words(seconds: u32) -> String {
    match (seconds / 3600, seconds / 60 % 60) {
        (0, 0) => format!("{seconds} sec"),
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} hr"),
        (hours, minutes) => format!("{hours} hr {minutes} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::CallOutcome;

    #[test]
    fn a_call_says_how_it_went() {
        let shown = |outcome: CallOutcome, from_me, seconds| {
            let CallWords { title, details, is_missed } = words(outcome.describe(false), from_me, seconds);

            (title, details.unwrap_or_default(), is_missed)
        };
        let line = |title: &str, details: &str, is_missed| (title.into(), details.into(), is_missed);

        assert_eq!(shown(CallOutcome::Answered, false, Some(200)), line("Voice call", "3 min", false));
        assert_eq!(shown(CallOutcome::Answered, true, Some(3700)), line("Voice call", "1 hr 1 min", false));
        assert_eq!(shown(CallOutcome::Missed, true, None), line("Voice call", "No answer", false));
        assert_eq!(shown(CallOutcome::Missed, false, None), line("Missed voice call", "", true));
        assert_eq!(shown(CallOutcome::Declined, false, None), line("Voice call", "Declined", false));
        assert_eq!(words(CallOutcome::Missed.describe(true), true, None).title, "Video call");
    }
}
