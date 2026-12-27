use std::ops::Range;

use super::links::split_links;

const BLOCK_MARK: &str = "```";
const MARKS: [&str; 5] = [BLOCK_MARK, "`", "*", "_", "~"];

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Look {
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_struck: bool,
    pub is_code: bool,
    // the "-" at the start of a line
    pub is_bullet: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part<'a> {
    pub text: &'a str,
    // its place in the whole text
    pub start: usize,
    pub look: Look,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BlockKind {
    Words,
    Quote,
    Code,
}

#[derive(Debug, PartialEq)]
pub struct Block<'a> {
    pub kind: BlockKind,
    pub parts: Vec<Part<'a>>,
}

// what people mark with *, _, ~, ` and > as WhatsApp writes it. nothing in the kept places
// is a mark, those are names that others chose
pub fn parse_words<'a>(text: &'a str, kept: impl IntoIterator<Item = Range<usize>>) -> Vec<Block<'a>> {
    let mut kept: Vec<Range<usize>> = kept.into_iter().collect();

    for part in split_links(text) {
        if part.address.is_some() {
            let start = part.text.as_ptr() as usize - text.as_ptr() as usize;

            kept.push(start..start + part.text.len());
        }
    }

    let mut parser = Parser { text, kept, blocks: Vec::new() };
    let mut written = 0;
    let mut place = 0;

    while let Some(inside) = parser.next_code(place) {
        let end = inside.end + BLOCK_MARK.len();

        // on one line it stays between the other words
        if text[inside.clone()].contains('\n') {
            let before = &text[written..inside.start - BLOCK_MARK.len()];

            parser.add_lines(written, before.strip_suffix('\n').unwrap_or(before));
            parser.add_code(inside);
            written = end + usize::from(text[end..].starts_with('\n'));
        }

        place = end;
    }

    parser.add_lines(written, &text[written..]);

    parser.blocks
}

// for places with room for one line only
pub fn plain_words(text: &str) -> String {
    let mut words = String::new();

    for block in parse_words(text, []) {
        if !words.is_empty() {
            words.push('\n');
        }

        for part in block.parts {
            words.push_str(if part.look.is_bullet { "•" } else { part.text });
        }
    }

    words
}

struct Parser<'a> {
    text: &'a str,
    kept: Vec<Range<usize>>,
    blocks: Vec<Block<'a>>,
}

impl<'a> Parser<'a> {
    // what stands between the next two marks
    fn next_code(&self, from: usize) -> Option<Range<usize>> {
        let start = from + self.text[from..].find(BLOCK_MARK)? + BLOCK_MARK.len();
        let end = start + self.text[start..].find(BLOCK_MARK)?;

        Some(start..end)
    }

    fn add_code(&mut self, inside: Range<usize>) {
        let code = &self.text[inside.clone()];
        let shown = code.trim_matches('\n');

        if shown.is_empty() {
            return;
        }

        let start = inside.start + (code.len() - code.trim_start_matches('\n').len());
        let look = Look { is_code: true, ..Look::default() };

        self.blocks.push(Block {
            kind: BlockKind::Code,
            parts: vec![Part { text: shown, start, look }],
        });
    }

    fn add_lines(&mut self, start: usize, lines: &'a str) {
        if lines.is_empty() {
            return;
        }

        let mut place = start;

        for line in lines.split('\n') {
            self.add_line(place, line);
            place += line.len() + 1;
        }
    }

    fn add_line(&mut self, start: usize, line: &'a str) {
        let is_quote = line.starts_with("> ") && line.len() > 2;
        let (kind, mut place) = if is_quote { (BlockKind::Quote, start + 2) } else { (BlockKind::Words, start) };
        let end = start + line.len();

        match self.blocks.last_mut() {
            Some(last) if last.kind == kind => last.parts.push(Part {
                text: "\n",
                start: start - 1,
                look: Look::default(),
            }),
            _ => self.blocks.push(Block { kind, parts: Vec::new() }),
        }

        let rest = &self.text[place..end];
        let has_bullet = (rest.starts_with("- ") || rest.starts_with("* ")) && !rest[2..].trim().is_empty();

        if has_bullet {
            self.add_part(place..place + 1, Look { is_bullet: true, ..Look::default() });
            place += 1;
        }

        self.add_marked(place..end, Look::default());
    }

    fn add_part(&mut self, place: Range<usize>, look: Look) {
        if place.is_empty() {
            return;
        }

        if let Some(block) = self.blocks.last_mut() {
            block.parts.push(Part {
                text: &self.text[place.clone()],
                start: place.start,
                look,
            });
        }
    }

    fn add_marked(&mut self, place: Range<usize>, look: Look) {
        let mut plain_start = place.start;
        let mut at = place.start;

        while let Some(letter) = self.text[at..place.end].chars().next() {
            if let Some(end) = self.kept_until(at) {
                at = end.min(place.end);
                continue;
            }

            let Some(mark) = MARKS.into_iter().find(|mark| self.text[at..place.end].starts_with(mark)) else {
                at += letter.len_utf8();
                continue;
            };

            let Some(inside) = self.find_marked(at, mark, place.end) else {
                at += mark.len();
                continue;
            };

            self.add_part(plain_start..at, look);
            at = inside.end + mark.len();
            plain_start = at;

            let mut inner = look;

            match mark {
                "*" => inner.is_bold = true,
                "_" => inner.is_italic = true,
                "~" => inner.is_struck = true,
                // nothing is a mark in there
                _ => {
                    inner.is_code = true;
                    self.add_part(inside, inner);
                    continue;
                }
            }

            self.add_marked(inside, inner);
        }

        self.add_part(plain_start..place.end, look);
    }

    fn kept_until(&self, at: usize) -> Option<usize> {
        self.kept.iter().find(|kept| kept.contains(&at)).map(|kept| kept.end)
    }

    // what stands between two marks, which count only at the borders of words
    fn find_marked(&self, at: usize, mark: &str, end: usize) -> Option<Range<usize>> {
        let before = self.text[..at].chars().next_back();
        let start = at + mark.len();
        let first = self.text[start..end].chars().next()?;

        let is_border = before.is_none_or(|letter| letter.is_whitespace() || "([{\"'*_~-:/".contains(letter));

        if !is_border || first.is_whitespace() || self.text[start..end].starts_with(mark) {
            return None;
        }

        let mut place = start + first.len_utf8();

        // a name can start right behind the mark
        if let Some(kept) = self.kept_until(start) {
            place = kept;
        }

        while place < end {
            if let Some(kept) = self.kept_until(place) {
                place = kept;
                continue;
            }

            let rest = &self.text[place..end];
            let letter = rest.chars().next()?;

            if rest.starts_with(mark) {
                let last = self.text[..place].chars().next_back()?;
                let after = self.text[place + mark.len()..].chars().next();

                if !last.is_whitespace() && after.is_none_or(|letter| !letter.is_alphanumeric()) {
                    return Some(start..place);
                }
            }

            place += letter.len_utf8();
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // b, i, s, c and - for the looks of each part
    fn read(text: &str) -> Vec<(String, String)> {
        let mut read = Vec::new();

        for block in parse_words(text, []) {
            for Part { text, look, .. } in block.parts {
                let marks = [
                    (look.is_bold, 'b'),
                    (look.is_italic, 'i'),
                    (look.is_struck, 's'),
                    (look.is_code, 'c'),
                    (look.is_bullet, '-'),
                ];
                let marks = marks.iter().filter(|(is_set, _)| *is_set).map(|(_, mark)| *mark).collect();

                read.push((marks, String::from(text)));
            }
        }

        read
    }

    #[test]
    fn marks_change_the_look_of_words() {
        let part = |marks: &str, text: &str| (String::from(marks), String::from(text));

        for (text, expected) in [
            ("*a b*", vec![part("b", "a b")]),
            ("say *hi* now", vec![part("", "say "), part("b", "hi"), part("", " now")]),
            ("*_x_ y*", vec![part("bi", "x"), part("b", " y")]),
            ("~old~, `a*b*`", vec![part("s", "old"), part("", ", "), part("c", "a*b*")]),
            ("```one line```", vec![part("c", "one line")]),
            ("- a", vec![part("-", "-"), part("", " a")]),
            ("(*ü*)", vec![part("", "("), part("b", "ü"), part("", ")")]),
        ] {
            assert_eq!(read(text), expected, "{text}");
        }
    }

    #[test]
    fn other_signs_stay() {
        for text in [
            "2*3*4",
            "snake_case_name",
            "*a",
            "**",
            "***",
            "a * b * c",
            "*a\nb*",
            "https://example.com/_a_/*b*",
            "``````",
            "-5",
            ">_<",
            "~",
            "",
        ] {
            assert_eq!(plain_words(text), text);
        }
    }

    #[test]
    fn no_letter_is_lost() {
        let text = "Hi *you*\n> _so_ it is\n> yes\n```\nlet a = *b;\n\n```\n- *one* 🎉\n1. two ~x~ `y`";
        let kinds: Vec<BlockKind> = parse_words(text, []).iter().map(|block| block.kind).collect();

        assert_eq!(kinds, [BlockKind::Words, BlockKind::Quote, BlockKind::Code, BlockKind::Words]);
        assert_eq!(plain_words(text), "Hi you\nso it is\nyes\nlet a = *b;\n• one 🎉\n1. two x y");

        for block in parse_words(text, []) {
            for part in block.parts {
                assert!(text[part.start..].starts_with(part.text));
            }
        }
    }

    #[test]
    fn a_name_is_not_marked_by_itself() {
        let text = "@~Bima and ~x~";
        let blocks = parse_words(text, Some(0..6));

        assert_eq!(blocks[0].parts[0].text, "@~Bima and ");
        assert!(blocks[0].parts[1].look.is_struck);
        assert!(parse_words("*@a*b*", Some(1..5))[0].parts[0].look.is_bold);
    }
}
