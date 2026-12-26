use emojis::Group;
use iced::widget::{Column, button, center, column, container, mouse_area, row, scrollable, text};
use iced::{Center, Element, Fill};

use super::emoji::EMOJI;
use super::events::with_events;
use super::{popup, search, style};
use crate::app::{
    App, EMOJI_GRID, EMOJI_GRID_HEIGHT, EMOJI_ROW_HEIGHT, EMOJI_SEARCH, EMOJIS_PER_ROW,
    EmojiMessage, EmojiPage, EmojiPicker, Message, SKIN_TONES, read_emoji_key,
};

const EMOJI_SIZE: f32 = 20.0;
const TAB_SIZE: f32 = 15.0;
const EDGE: f32 = 10.0;
const WIDTH: f32 = EMOJIS_PER_ROW as f32 * EMOJI_ROW_HEIGHT;

const PAGES: [(EmojiPage, &str); 10] = [
    (EmojiPage::Recent, "🕒"),
    (EmojiPage::Group(Group::SmileysAndEmotion), "😀"),
    (EmojiPage::Group(Group::PeopleAndBody), "👋"),
    (EmojiPage::Group(Group::AnimalsAndNature), "🐻"),
    (EmojiPage::Group(Group::FoodAndDrink), "🍔"),
    (EmojiPage::Group(Group::TravelAndPlaces), "🚗"),
    (EmojiPage::Group(Group::Activities), "⚽"),
    (EmojiPage::Group(Group::Objects), "💡"),
    (EmojiPage::Group(Group::Symbols), "💯"),
    (EmojiPage::Group(Group::Flags), "🏁"),
];

pub fn view(app: &App) -> Element<'_, Message> {
    let picker = &app.emoji_picker;

    let field = search::field(
        EMOJI_SEARCH,
        "Search",
        &picker.search,
        Message::Emoji(EmojiMessage::FocusSearch),
        |text| Message::Emoji(EmojiMessage::Search(text)),
    );
    let hand = emojis::get("✋").and_then(|hand| hand.with_skin_tone(picker.tone));
    let tone = emoji_button(
        hand.map_or("✋", |hand| hand.as_str()),
        picker.is_choosing_tone,
        EmojiMessage::ChooseTone,
    );

    let content = column![
        pages(picker),
        row![container(field).width(Fill), tone].spacing(6).align_y(Center),
        if picker.is_choosing_tone { tones(picker) } else { title(picker) },
        grid(picker),
    ]
    .spacing(8)
    .width(WIDTH);

    // at the end of the grid the wheel would reach what closes the picker
    let content = mouse_area(container(content).padding(EDGE)).on_scroll(|_delta| Message::Nothing);

    popup::frame(with_events(content, read_emoji_key), style::POPUP_RADIUS)
}

fn pages(picker: &EmojiPicker) -> Element<'_, Message> {
    let is_searching = !picker.search.trim().is_empty();
    let mut line = row![];

    for (page, emoji) in PAGES {
        let is_open = picker.page == page && !is_searching;
        let label = text(emoji).font(EMOJI).size(TAB_SIZE);

        let tab = button(container(label).center_x(Fill).center_y(28))
            .width(Fill)
            .padding(0)
            .style(style::emoji_button(is_open))
            .on_press(Message::Emoji(EmojiMessage::Show(page)));

        line = line.push(tab);
    }

    line.into()
}

fn title(picker: &EmojiPicker) -> Element<'_, Message> {
    let title = match picker.page {
        _ if !picker.search.trim().is_empty() => "Search results",
        EmojiPage::Recent => "Recent",
        EmojiPage::Group(Group::SmileysAndEmotion) => "Smileys & Emotion",
        EmojiPage::Group(Group::PeopleAndBody) => "People & Body",
        EmojiPage::Group(Group::AnimalsAndNature) => "Animals & Nature",
        EmojiPage::Group(Group::FoodAndDrink) => "Food & Drink",
        EmojiPage::Group(Group::TravelAndPlaces) => "Travel & Places",
        EmojiPage::Group(Group::Activities) => "Activities",
        EmojiPage::Group(Group::Objects) => "Objects",
        EmojiPage::Group(Group::Symbols) => "Symbols",
        EmojiPage::Group(Group::Flags) => "Flags",
    };
    let title = text(title)
        .size(13)
        .style(style::ink(|colors| colors.secondary));

    container(title)
        .height(EMOJI_ROW_HEIGHT)
        .align_y(Center)
        .padding([0, 6])
        .into()
}

// takes the place of the title, so nothing moves
fn tones(picker: &EmojiPicker) -> Element<'_, Message> {
    let mut line = row![];

    for tone in SKIN_TONES {
        let hand = emojis::get("✋").and_then(|hand| hand.with_skin_tone(tone));

        if let Some(hand) = hand {
            let is_chosen = picker.tone == tone;

            line = line.push(emoji_button(hand.as_str(), is_chosen, EmojiMessage::Tone(tone)));
        }
    }

    line.into()
}

fn grid(picker: &EmojiPicker) -> Element<'_, Message> {
    let shown = picker.shown();

    if shown.is_empty() {
        let words = text("No emojis found")
            .size(14)
            .style(style::ink(|colors| colors.secondary));

        return center(words).height(EMOJI_GRID_HEIGHT).into();
    }

    let mut rows = Column::new().width(Fill);

    for (row_number, emojis) in shown.chunks(EMOJIS_PER_ROW).enumerate() {
        let mut line = row![];

        for (column_number, emoji) in emojis.iter().enumerate() {
            let place = row_number * EMOJIS_PER_ROW + column_number;
            let is_marked = place == picker.marked;

            line = line.push(emoji_button(emoji, is_marked, EmojiMessage::Pick(emoji)));
        }

        rows = rows.push(line);
    }

    scrollable(rows)
        .id(EMOJI_GRID)
        .direction(style::scrollbar_of(2.0))
        .height(EMOJI_GRID_HEIGHT)
        .style(style::scrollbar)
        .into()
}

fn emoji_button<'a>(emoji: &'a str, is_lit: bool, message: EmojiMessage) -> Element<'a, Message> {
    let emoji = text(emoji).font(EMOJI).size(EMOJI_SIZE);

    button(container(emoji).center(EMOJI_ROW_HEIGHT))
        .padding(0)
        .style(style::emoji_button(is_lit))
        .on_press(Message::Emoji(message))
        .into()
}
