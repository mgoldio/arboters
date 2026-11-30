use tokenizers::Tokenizer;

use super::labels::{Argument, Tag};

#[derive(Debug, thiserror::Error)]
#[error("the tokenizer could not read the text")]
pub struct TokenizerError(#[source] pub Box<dyn std::error::Error + Send + Sync>);

/// One message as the model reads it: transliterated to ASCII, then tokenized with its prefix and
/// a closing line break.
#[derive(Debug)]
pub struct Line {
    characters: Vec<char>,
    text: Vec<u8>,
    places: Vec<usize>,
    ids: Vec<u32>,
    offsets: Vec<(isize, isize)>,
}

impl Line {
    pub fn new(
        tokenizer: &Tokenizer,
        prefix: &str,
        original: &str,
    ) -> Result<Self, TokenizerError> {
        let Ascii {
            characters,
            text,
            places,
        } = Ascii::of(original);
        let written = format!("{prefix}{text}\n");
        let encoding = tokenizer
            .encode(written.as_str(), false)
            .map_err(TokenizerError)?;
        let prefix = signed(prefix.len());
        let offsets = encoding
            .get_offsets()
            .iter()
            .map(|&(start, end)| {
                let piece = written.as_bytes().get(start..end).unwrap_or_default();
                let spaces = piece.iter().take_while(|&&byte| python_space(byte)).count();
                (signed(start + spaces) - prefix, signed(end) - prefix)
            })
            .collect();
        Ok(Self {
            characters,
            text: text.into_bytes(),
            places,
            ids: encoding.get_ids().to_vec(),
            offsets,
        })
    }

    pub fn ids(&self) -> &[u32] {
        &self.ids
    }

    /// The original text a run of tokens covers, less punctuation the tokenizer joined to its end,
    /// widened to whole words; none when the run covers no text of the message.
    pub fn span(&self, first: usize, last: usize, trailing: &[u8]) -> Option<String> {
        let (start, end) = self.characters_of(first, last, trailing)?;
        let mut start = usize::try_from(start).ok()?;
        let mut end = usize::try_from(end).ok()?;
        while start > 0 && self.text.get(start - 1).is_some_and(|&byte| word(byte)) {
            start -= 1;
        }
        while self.text.get(end).is_some_and(|&byte| word(byte)) {
            end += 1;
        }
        let first = self.places.iter().rposition(|&place| place <= start)?;
        let last = self.places.iter().position(|&place| place >= end)?;
        Some(self.characters.get(first..last)?.iter().collect())
    }

    fn characters_of(&self, first: usize, last: usize, trailing: &[u8]) -> Option<(isize, isize)> {
        let start = self.offsets.get(first)?.0;
        let (last_start, last_end) = *self.offsets.get(last)?;
        let mut end = last_end.min(signed(self.text.len()));
        if start < 0 {
            return None;
        }
        while end > start
            && end - 1 > last_start
            && usize::try_from(end - 1)
                .ok()
                .and_then(|index| self.text.get(index))
                .is_some_and(|byte| trailing.contains(byte))
        {
            end -= 1;
        }
        (start < end).then_some((start, end))
    }
}

/// A message in ASCII: each character transliterated on its own, and where each one starts in the
/// ASCII text, then its length.
struct Ascii {
    characters: Vec<char>,
    text: String,
    places: Vec<usize>,
}

impl Ascii {
    fn of(original: &str) -> Self {
        let characters: Vec<char> = original.chars().collect();
        let mut text = String::new();
        let mut places = Vec::with_capacity(characters.len() + 1);
        for &character in &characters {
            places.push(text.len());
            text.push_str(any_ascii::any_ascii_char(character));
        }
        places.push(text.len());
        Self {
            characters,
            text,
            places,
        }
    }
}

/// Tagged runs of tokens as (first, last, argument): a `begins` and the `inside` tags of the same
/// argument after it; an `inside` with no run of its argument open starts one.
pub fn runs(tags: &[Option<Tag>]) -> Vec<(usize, usize, Argument)> {
    let mut found = Vec::new();
    let mut open: Option<(usize, usize, Argument)> = None;
    for (index, &tag) in tags.iter().enumerate() {
        if let (Some((first, _, argument)), Some(Tag::Inside(inside))) = (open, tag)
            && inside == argument
        {
            open = Some((first, index, argument));
            continue;
        }
        found.extend(open.take());
        open = match tag {
            Some(Tag::Begins(argument) | Tag::Inside(argument)) => Some((index, index, argument)),
            None => None,
        };
    }
    found.extend(open);
    found
}

fn signed(value: usize) -> isize {
    isize::try_from(value).unwrap_or(isize::MAX)
}

const fn word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

const fn python_space(byte: u8) -> bool {
    matches!(
        byte,
        b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c | 0x1c..=0x1f
    )
}

#[cfg(test)]
mod tests;
