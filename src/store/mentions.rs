use rusqlite::{Connection, Result};

use super::Store;
use super::contacts::{name_of, resolve_id};

// someone who is named in a text
#[derive(Debug, Clone, PartialEq)]
pub struct Mention {
    // the bytes of the shown text that name them, with the @
    pub start: usize,
    pub end: usize,
    // none when everyone is meant
    pub person: Option<String>,
}

// what a message says about it
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mentioned {
    pub people: Vec<String>,
    pub has_everyone: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct NamedText {
    pub text: String,
    pub mentions: Vec<Mention>,
}

// shorter ones are more likely typed by hand
const SHORTEST_GUESS: usize = 7;

impl Store {
    pub fn name_mentions(&self, text: &str, mentioned: Option<&Mentioned>) -> Result<String> {
        Ok(name_mentions(&self.lock(), text, mentioned, false)?.text)
    }
}

// Whatsapp writes the number or the hidden id of a person behind an @. What the message says
// about it is missing in old ones, in quotes and after a change, then only known people count.
pub fn name_mentions(
    connection: &Connection,
    text: &str,
    mentioned: Option<&Mentioned>,
    is_edited: bool,
) -> Result<NamedText> {
    let mut named = NamedText::default();
    let mut rest = 0;

    for (at, _) in text.match_indices('@') {
        if at < rest || text[..at].ends_with(|letter: char| letter.is_alphanumeric()) {
            continue;
        }

        let word = first_word(&text[at + 1..]);
        let means_everyone = mentioned.is_some_and(|mentioned| mentioned.has_everyone)
            && ["all", "everyone"].iter().any(|everyone| word.eq_ignore_ascii_case(everyone));
        let person = if means_everyone {
            None
        } else {
            find_person(connection, word, mentioned, is_edited)?
        };

        if person.is_none() && !means_everyone {
            continue;
        }

        let end = at + 1 + word.len();
        named.text.push_str(&text[rest..at]);
        let start = named.text.len();

        match &person {
            Some(person) => {
                named.text.push('@');
                named.text.push_str(&name_of(connection, person)?);
            }
            None => named.text.push_str(&text[at..end]),
        }

        named.mentions.push(Mention { start, end: named.text.len(), person });
        rest = end;
    }

    named.text.push_str(&text[rest..]);

    Ok(named)
}

fn first_word(text: &str) -> &str {
    let end = text
        .find(|letter: char| !letter.is_alphanumeric())
        .unwrap_or(text.len());

    &text[..end]
}

fn find_person(
    connection: &Connection,
    digits: &str,
    mentioned: Option<&Mentioned>,
    is_edited: bool,
) -> Result<Option<String>> {
    if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return Ok(None);
    }

    let listed = mentioned
        .iter()
        .flat_map(|mentioned| &mentioned.people)
        .find(|id| id.split(['@', ':']).next() == Some(digits));

    if let Some(id) = listed {
        return resolve_id(connection, id).map(Some);
    }

    if mentioned.is_some() && !is_edited || digits.len() < SHORTEST_GUESS {
        return Ok(None);
    }

    let mut question = connection.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM contacts WHERE id = ?1)
             OR EXISTS (SELECT 1 FROM id_links WHERE lid = ?1)
             OR EXISTS (SELECT 1 FROM group_members WHERE person = ?1)",
    )?;

    for server in ["lid", "s.whatsapp.net"] {
        let id = format!("{digits}@{server}");

        if question.query_row([&id], |row| row.get(0))? {
            return resolve_id(connection, &id).map(Some);
        }
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const HIDDEN: &str = "221234567890123";

    fn store() -> Store {
        let store = Store::open(Path::new(":memory:")).unwrap();
        store.link_ids(&format!("{HIDDEN}@lid"), "12025550143@s.whatsapp.net").unwrap();

        store
    }

    fn people(ids: &[&str]) -> Mentioned {
        Mentioned { people: ids.iter().map(|id| String::from(*id)).collect(), has_everyone: false }
    }

    fn shown(store: &Store, text: &str, mentioned: Option<&Mentioned>) -> String {
        store.name_mentions(text, mentioned).unwrap()
    }

    #[test]
    fn a_hidden_id_becomes_the_best_known_name() {
        let store = store();
        let text = format!("(@{HIDDEN}), hi @{HIDDEN}!");
        let listed = people(&[&format!("{HIDDEN}@lid")]);

        for mentioned in [Some(&listed), None] {
            assert_eq!(shown(&store, &text, mentioned), "(@+1 202-555-0143), hi @+1 202-555-0143!");
        }

        store.set_push_name("12025550143@s.whatsapp.net", "eka").unwrap();
        assert_eq!(shown(&store, &text, None), "(@~eka), hi @~eka!");

        store.set_full_name("12025550143@s.whatsapp.net", "Eka é").unwrap();
        let named = name_mentions(&store.lock(), &text, None, false).unwrap();

        assert_eq!(named.text, "(@Eka é), hi @Eka é!");
        assert_eq!(named.mentions.len(), 2);

        for mention in named.mentions {
            assert_eq!(&named.text[mention.start..mention.end], "@Eka é");
            assert_eq!(mention.person.as_deref(), Some("12025550143@s.whatsapp.net"));
        }
    }

    #[test]
    fn a_stranger_is_shown_by_number_only_when_the_message_names_them() {
        let store = store();
        let text = "ask @12025550199";

        assert_eq!(shown(&store, text, Some(&people(&["12025550199@s.whatsapp.net"]))), "ask @+1 202-555-0199");
        assert_eq!(shown(&store, text, None), text);
    }

    #[test]
    fn what_is_no_mention_stays() {
        let store = store();

        for text in ["mail@12025550143.example", "room @123", "@", "@everyone", "ends with @12025550143x"] {
            assert_eq!(shown(&store, text, None), text);
        }

        // typed by hand, the message says that nobody is meant
        let typed = format!("@{HIDDEN}");
        assert_eq!(shown(&store, &typed, Some(&Mentioned::default())), typed);
    }

    #[test]
    fn everyone_can_be_meant() {
        let store = store();
        let mentioned = Mentioned { has_everyone: true, ..Mentioned::default() };
        let named = name_mentions(&store.lock(), "hey @all", Some(&mentioned), false).unwrap();

        assert_eq!(named.text, "hey @all");
        assert_eq!(named.mentions, [Mention { start: 4, end: 8, person: None }]);
    }
}
