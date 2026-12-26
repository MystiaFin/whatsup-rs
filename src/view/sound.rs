use iced::widget::{Space, button, center, column, container, row, stack, text};
use iced::{Center, Element, Fill};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::icon::{Icon, icon};
use super::over::over;
use super::photo::{Download, follow_scrolling, length_label};
use super::seek_bar::seek_bar;
use super::spinner::spinner;
use super::style::{self, Pick};
use crate::app::{App, Message, Photo, PlayingSound, SoundMessage};
use crate::store::{self, Kind, ME};

pub const WIDTH: f32 = 330.0;
const PICTURE_SIZE: f32 = 48.0;
const PLAY_SIZE: f32 = 36.0;
const WAVE_HEIGHT: f32 = 28.0;
const BAR_HEIGHT: f32 = 48.0;

// a voice message or a sound, both play inside their bubble
pub fn view<'a>(app: &'a App, message: &'a store::Message, file: Option<&'a Photo>) -> Element<'a, Message> {
    let playing = app.playing_sound(&message.id);
    let share = playing.map_or(0.0, |sound| sound.position() / sound.seconds());

    let id = message.id.clone();
    let dot: Pick = if message.is_played {
        |colors| colors.read
    } else {
        |colors| colors.accent
    };
    let wave = seek_bar(share, WAVE_HEIGHT, move |share| {
        Message::Sound(SoundMessage::Seek(id.clone(), share))
    })
    .wave(message.facts.wave.as_deref())
    .colors(style::time_color(message.from_me), wave_rest(message.from_me), dot);

    let seconds = match playing {
        Some(sound) => sound.position() as u32,
        None => message.facts.seconds.unwrap_or(0),
    };
    let label = text(length_label(seconds))
        .size(11)
        .style(style::ink(style::time_color(message.from_me)));

    let middle = column![Space::new().height(6), wave, label].width(Fill);
    let play = play_button(message, file, playing);
    let picture = side_picture(app, message, playing);

    let content = row![picture, play, middle].spacing(8).align_y(Center);
    let tile = container(content).width(WIDTH).padding([4, 8]);

    over(tile, follow_scrolling(message, file)).into()
}

fn wave_rest(from_me: bool) -> Pick {
    if from_me {
        |colors| colors.time_out.scale_alpha(0.45)
    } else {
        |colors| colors.time_in.scale_alpha(0.45)
    }
}

fn play_button<'a>(
    message: &store::Message,
    file: Option<&Photo>,
    playing: Option<&PlayingSound>,
) -> Element<'a, Message> {
    let download = Download::of(message, file);
    let press = Message::Sound(SoundMessage::Press(message.id.clone()));
    let is_playing = playing.is_some_and(PlayingSound::is_playing);

    let (shape, on_press) = match download {
        _ if is_playing => (Icon::Pause, press),
        Download::Ready => (Icon::Play, press),
        _ if playing.is_some() => (Icon::Play, press),
        Download::Offered(_) | Download::Failed => match download.on_press(message) {
            Some(load) => (Icon::Save, load),
            None => (Icon::Save, press),
        },
        Download::Loading | Download::Gone => {
            return container(spinner(24.0, |colors| colors.secondary))
                .center(PLAY_SIZE)
                .into();
        }
    };

    button(center(icon(shape, 28.0, style::time_color(message.from_me))))
        .width(PLAY_SIZE)
        .height(PLAY_SIZE)
        .padding(0)
        .style(style::bare_button)
        .on_press(on_press)
        .into()
}

// who speaks, and the speed while they do
fn side_picture<'a>(
    app: &'a App,
    message: &'a store::Message,
    playing: Option<&PlayingSound>,
) -> Element<'a, Message> {
    if message.kind != Kind::Voice {
        let sign = icon(Icon::Sound, 24.0, |colors| colors.on_accent);

        return container(sign)
            .center(PICTURE_SIZE)
            .style(style::badge)
            .into();
    }

    if playing.is_some() {
        let label = text(format!("{}×", app.sound_speed)).size(13).font(style::MEDIUM);
        let change = button(container(label).padding([4, 0]).center_x(Fill))
            .width(PICTURE_SIZE)
            .padding(0)
            .style(style::photo_button)
            .on_press(Message::Sound(SoundMessage::ChangeSpeed));

        return container(change).center(PICTURE_SIZE).into();
    }

    let (sender, name) = if message.from_me {
        (app.own_id.as_deref().unwrap_or(ME), "You")
    } else {
        (message.sender.as_str(), message.sender_name.as_str())
    };
    let color: Pick = if message.is_played {
        |colors| colors.read
    } else {
        |colors| colors.accent
    };
    let sign = container(icon(Icon::Voice, 18.0, color))
        .align_right(Fill)
        .align_bottom(Fill);

    stack![avatar(app, sender, name, PICTURE_SIZE), sign].into()
}

// above a chat, while something from another chat plays
pub fn bar(app: &App) -> Option<Element<'_, Message>> {
    let sound = app.sound.as_ref()?;

    if app.playing_sound(&sound.id).is_some() {
        return None;
    }

    let shape = if sound.is_playing() { Icon::Pause } else { Icon::Play };
    let sign = |shape, message| {
        button(icon(shape, 22.0, |colors| colors.secondary))
            .padding(6)
            .style(style::round_button)
            .on_press(Message::Sound(message))
    };
    let position = text(length_label(sound.position() as u32))
        .size(13)
        .style(style::ink(|colors| colors.secondary));

    let line = row![
        sign(shape, SoundMessage::PressPlaying),
        ellipsis(sound.title.as_str(), 14.2, |colors| colors.text),
        position,
        sign(Icon::Close, SoundMessage::Stop),
    ]
    .spacing(10)
    .align_y(Center);

    let bar = container(line)
        .center_y(BAR_HEIGHT)
        .padding([0, 16])
        .style(style::fill(|colors| colors.surface));

    Some(bar.into())
}
