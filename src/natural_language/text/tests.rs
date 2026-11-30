use super::*;
use crate::natural_language::labels::Tag;

const TRAILING: &[u8] = b",.!?;";

/// A line whose tokens cover the given pieces of its ASCII text, as `(start, end)` there.
fn line(original: &str, tokens: &[(isize, isize)]) -> Line {
    let Ascii {
        characters,
        text,
        places,
    } = Ascii::of(original);
    Line {
        characters,
        text: text.into_bytes(),
        places,
        ids: vec![0; tokens.len()],
        offsets: tokens.to_vec(),
    }
}

#[test]
fn a_run_inside_a_word_covers_the_whole_word_underscores_included() {
    let line = line("ping bob_endgame thursday", &[(5, 8), (19, 25)]);
    assert_eq!(line.span(0, 0, TRAILING).as_deref(), Some("bob_endgame"));
    assert_eq!(line.span(1, 1, TRAILING).as_deref(), Some("thursday"));
}

#[test]
fn punctuation_joined_to_a_run_s_last_token_is_left_out() {
    let line = line("is knight42? round 6.", &[(3, 12), (19, 20), (20, 21)]);
    assert_eq!(line.span(0, 0, TRAILING).as_deref(), Some("knight42"));
    assert_eq!(line.span(1, 2, TRAILING).as_deref(), Some("6."));
}

#[test]
fn a_span_is_given_in_the_characters_it_was_transliterated_from() {
    let line = line("ping knight42’s game", &[(5, 13), (13, 15)]);
    assert_eq!(line.span(0, 1, TRAILING).as_deref(), Some("knight42’s"));
}

#[test]
fn the_prefix_and_the_closing_line_break_cover_no_text() {
    let line = line("standings", &[(-5, -4), (9, 9)]);
    assert_eq!(line.span(0, 0, TRAILING), None);
    assert_eq!(line.span(1, 1, TRAILING), None);
}

#[test]
fn inside_tags_continue_a_run_of_their_argument_or_start_one() {
    use Argument::{League, Player};
    let tags = [
        Some(Tag::Begins(Player)),
        Some(Tag::Inside(Player)),
        Some(Tag::Inside(League)),
        None,
        Some(Tag::Inside(Player)),
    ];
    assert_eq!(
        runs(&tags),
        vec![(0, 1, Player), (2, 2, League), (4, 4, Player)]
    );
}
