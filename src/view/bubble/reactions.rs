use iced::alignment::Horizontal;
use iced::widget::{column, container, row, text};
use iced::{Center, Element, Point};

use super::super::click::on_press;
use super::super::emoji::EMOJI;
use super::super::over::over;
use super::super::style;
use crate::app::{Message, MessageAction};
use crate::store::{self, Reaction};

const MOST_EMOJIS: usize = 3;
const EMOJI_SIZE: f32 = 14.0;
const COUNT_SIZE: f32 = 12.0;
// the pill lies over the lower edge of the bubble
const OVERLAP: f32 = 6.0;

pub fn with_reactions<'a>(
    bubble: Element<'a, Message>,
    message: &'a store::Message,
) -> Element<'a, Message> {
    if message.reactions.is_empty() {
        return bubble;
    }

    let side = if message.from_me {
        Horizontal::Right
    } else {
        Horizontal::Left
    };

    let id = message.id.clone();
    let show_reactors = on_press(move |at: Point| {
        Message::Act(id.clone(), MessageAction::ShowReactors(at.into()))
    });
    let pill = container(over(pill(&message.reactions), show_reactors)).padding([0, 8]);

    column![bubble, pill]
        .spacing(-OVERLAP)
        .align_x(side)
        .into()
}

fn pill(reactions: &[Reaction]) -> Element<'_, Message> {
    let mut line = row![].spacing(2).align_y(Center);

    for reaction in reactions.iter().take(MOST_EMOJIS) {
        line = line.push(text(reaction.emoji.as_str()).font(EMOJI).size(EMOJI_SIZE));
    }

    let total: u32 = reactions.iter().map(|reaction| reaction.count).sum();

    if total > 1 {
        let count = text(total)
            .size(COUNT_SIZE)
            .style(style::ink(|colors| colors.secondary));

        line = line.push(container(count).padding([0, 2]));
    }

    container(line)
        .padding([3, 6])
        .style(style::reaction_pill)
        .into()
}
