use iced::widget::{Row, Space, button, container, row, text};
use iced::{Center, Element, Fill};

use super::hint::hinted_above;
use super::icon::{Icon, icon};
use super::photo::length_label;
use super::style;
use crate::app::{Message, NewVoice, RecordingMessage};
use crate::media::recording::Recording;

const BARS: usize = 60;
const BAR_WIDTH: f32 = 3.0;
const HIGHEST_BAR: f32 = 24.0;
const LOWEST_BAR: f32 = 3.0;
// speech is far below the loudest sound there can be
const GAIN: f32 = 4.0;
const DOT: f32 = 10.0;

// in the place of the field while the microphone is open
pub fn line(voice: &NewVoice) -> Element<'_, Message> {
    let recording = voice.recording.as_ref();
    let seconds = recording.map_or(0, Recording::seconds);

    let cancel = button(icon(Icon::Delete, 24.0, |colors| colors.text))
        .padding(8)
        .style(style::round_button)
        .on_press(Message::Recording(RecordingMessage::Cancel));
    let cancel = hinted_above(cancel, "Cancel");
    let dot = container(Space::new().width(DOT).height(DOT)).style(style::recording_dot);
    let send = button(icon(Icon::Send, 20.0, |colors| colors.on_accent))
        .padding(8)
        .style(style::accent_button)
        .on_press_maybe(recording.map(|_| Message::Recording(RecordingMessage::Send)));
    let send = hinted_above(send, "Send");

    row![
        Space::new().width(Fill),
        cancel,
        dot,
        text(length_label(seconds)).size(15),
        wave(recording),
        send
    ]
    .spacing(12)
    .align_y(Center)
    .into()
}

// the newest sound is on the right
fn wave<'a>(recording: Option<&Recording>) -> Element<'a, Message> {
    let loudness = recording.map_or_else(Vec::new, |recording| recording.loudness(BARS));
    let mut bars = Row::new().spacing(2).align_y(Center);

    for volume in loudness {
        let height = (volume * GAIN * HIGHEST_BAR).clamp(LOWEST_BAR, HIGHEST_BAR);
        let bar = Space::new().width(BAR_WIDTH).height(height);

        bars = bars.push(container(bar).style(style::fill(|colors| colors.secondary)));
    }

    container(bars)
        .align_right(BARS as f32 * (BAR_WIDTH + 2.0))
        .center_y(HIGHEST_BAR)
        .into()
}
