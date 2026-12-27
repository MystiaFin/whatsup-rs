use iced::Element;

use super::dialog::{self, Choice};
use super::icon::Icon;
use super::popup::{self, Entry};
use crate::app::{
    App, ChatAction, ChatSelectionMessage, GroupAction, InfoMessage, LockMessage, MUTE_TIMES, Message, NewGroupMessage, row_actions,
};
use crate::whatsapp::Member;

// above the list, for all chats
pub fn all_chats<'a>() -> Element<'a, Message> {
    let select = Message::SelectChats(ChatSelectionMessage::Start);
    let new_group = Message::NewGroup(NewGroupMessage::Open);
    let entries = vec![
        Entry::new(Icon::AddGroupLine, "New group", new_group),
        Entry::new(Icon::Select, "Select chats", select),
        Entry::new(Icon::Read, "Mark all as read", Message::MarkAllRead),
    ];
    let log_out = Entry {
        turns_red: true,
        ..Entry::new(Icon::Leave, "Log out", Message::AskLogOut)
    };

    let lock = Entry::new(Icon::Lock, "App lock", Message::Lock(LockMessage::Close));

    popup::menu(vec![entries, vec![lock, log_out]])
}

// none when the chat is gone
pub fn row<'a>(app: &App, id: &str) -> Option<Element<'a, Message>> {
    let now = chrono::Utc::now().timestamp();
    let actions = row_actions(app.chat(id)?, app.is_blocked(id), now);

    Some(menu(id, actions))
}

pub fn open_chat<'a>(app: &App, id: &str) -> Element<'a, Message> {
    let now = chrono::Utc::now().timestamp();

    menu(id, app.open_chat_actions(id, now))
}

fn menu<'a>(id: &str, actions: Vec<ChatAction>) -> Element<'a, Message> {
    let (last, first): (Vec<_>, Vec<_>) = actions.into_iter().partition(|action| action.is_last());
    let entries = |actions: Vec<ChatAction>| {
        actions.into_iter().map(|action| entry(id, action)).collect()
    };

    popup::menu(vec![entries(first), entries(last)])
}

pub fn mute_times<'a>(id: &str) -> Element<'a, Message> {
    let mut entries = Vec::new();

    for (label, seconds) in MUTE_TIMES {
        let message = Message::ActOnChat(String::from(id), ChatAction::Mute(seconds));

        entries.push(Entry::new(Icon::Muted, label, message));
    }

    popup::menu(vec![entries])
}

pub fn entry(id: &str, action: ChatAction) -> Entry {
    let is_group = id.ends_with("@g.us");

    let (icon, label) = match action {
        ChatAction::ShowInfo if is_group => (Icon::Info, "Group info"),
        ChatAction::ShowInfo => (Icon::Info, "Contact info"),
        ChatAction::Search => (Icon::Search, "Search"),
        ChatAction::Select => (Icon::Select, "Select messages"),
        ChatAction::Close => (Icon::CloseRound, "Close chat"),
        ChatAction::Pin => (Icon::PinLine, "Pin chat"),
        ChatAction::Unpin => (Icon::Unpin, "Unpin chat"),
        ChatAction::Archive => (Icon::Archive, "Archive chat"),
        ChatAction::Unarchive => (Icon::Archive, "Unarchive chat"),
        ChatAction::ChooseMuteTime | ChatAction::Mute(_) => (Icon::Muted, "Mute notifications"),
        ChatAction::Unmute => (Icon::Bell, "Unmute notifications"),
        ChatAction::MarkRead => (Icon::Read, "Mark as read"),
        ChatAction::MarkUnread => (Icon::Unread, "Mark as unread"),
        ChatAction::AddFavorite => (Icon::Heart, "Add to Favorites"),
        ChatAction::RemoveFavorite => (Icon::Heart, "Remove from Favorites"),
        ChatAction::ChooseTimer | ChatAction::SetTimer(_) => (Icon::Timer, "Disappearing messages"),
        ChatAction::Export => (Icon::Save, "Export chat"),
        ChatAction::Report => (Icon::Report, "Report"),
        ChatAction::Block => (Icon::Blocked, "Block"),
        ChatAction::Unblock => (Icon::Blocked, "Unblock"),
        ChatAction::Clear => (Icon::Clear, "Clear chat"),
        ChatAction::Delete if is_group => (Icon::Delete, "Delete group"),
        ChatAction::Delete => (Icon::Delete, "Delete chat"),
        ChatAction::LeaveGroup => (Icon::Leave, "Exit group"),
    };
    let message = Message::ActOnChat(String::from(id), action);

    Entry {
        is_dangerous: action.asks_first(),
        has_submenu: action == ChatAction::ChooseMuteTime,
        ..Entry::new(icon, label, message)
    }
}

pub fn member<'a>(member: &Member, i_am_admin: bool) -> Element<'a, Message> {
    let id = member.id.as_str();
    let info = Message::Info(InfoMessage::Open(String::from(id)));
    let write = Message::OpenPerson(String::from(id));

    let mut entries = vec![
        Entry::new(Icon::Bubble, format!("Message {}", member.name), write),
        Entry::new(Icon::Info, "Contact info", info),
    ];

    if !i_am_admin {
        return popup::menu(vec![entries]);
    }

    let (label, action) = if member.is_admin {
        ("Dismiss as admin", GroupAction::DismissAdmin(member.clone()))
    } else {
        ("Make group admin", GroupAction::MakeAdmin(member.clone()))
    };
    let remove = Message::ActOnGroup(GroupAction::Remove(member.clone()));

    entries.push(Entry::new(Icon::Group, label, Message::ActOnGroup(action)));
    entries.push(Entry::new(Icon::Leave, "Remove", remove));

    popup::menu(vec![entries])
}

pub fn chat_question<'a>(app: &App, id: &str, action: ChatAction) -> Element<'a, Message> {
    let name = app
        .chat(id)
        .map(|chat| chat.name.clone())
        .or_else(|| app.name_of(id))
        .unwrap_or_else(|| String::from("this chat"));

    let (words, details, label) = match action {
        ChatAction::Clear => (
            format!("Clear the chat {name}?"),
            "The messages are removed here and on your phone. Starred messages stay.",
            "Clear chat",
        ),
        ChatAction::LeaveGroup => (
            format!("Exit {name}?"),
            "You will not get new messages of this group. The messages so far stay.",
            "Exit group",
        ),
        ChatAction::Report => (
            format!("Report {name}?"),
            "The newest message from someone else is sent to WhatsApp. Nobody in the chat is told.",
            "Report",
        ),
        ChatAction::Block => (
            format!("Block {name}?"),
            "Blocked contacts can no longer call you or send you messages.",
            "Block",
        ),
        _ => (
            format!("Delete the chat {name}?"),
            "All its messages are removed here and on your phone.",
            "Delete chat",
        ),
    };

    let choice = Choice {
        label,
        message: Message::ActOnChat(String::from(id), action),
        is_dangerous: true,
    };

    dialog::question(words, details, vec![choice])
}

pub fn remove_question<'a>(member: &Member) -> Element<'a, Message> {
    let choice = Choice {
        label: "Remove",
        message: Message::ActOnGroup(GroupAction::Remove(member.clone())),
        is_dangerous: true,
    };

    dialog::question(
        format!("Remove {} from the group?", member.name),
        "Everyone in the group can see that.",
        vec![choice],
    )
}

pub fn delete_question<'a>(ids: &[String]) -> Element<'a, Message> {
    let words = match ids.len() {
        1 => String::from("Delete this chat?"),
        count => format!("Delete {count} chats?"),
    };
    let choice = Choice {
        label: "Delete",
        message: Message::SelectChats(ChatSelectionMessage::Delete(ids.to_vec())),
        is_dangerous: true,
    };

    dialog::question(
        words,
        "All their messages are removed here and on your phone.",
        vec![choice],
    )
}

pub fn log_out_question<'a>() -> Element<'a, Message> {
    let choice = Choice {
        label: "Log out",
        message: Message::LinkAgain,
        is_dangerous: true,
    };

    dialog::question(
        String::from("Log out?"),
        "You have to scan a code with your phone to use this app again.",
        vec![choice],
    )
}
