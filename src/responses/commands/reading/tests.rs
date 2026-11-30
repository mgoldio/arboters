use super::*;
use crate::testing::reading;

#[test]
fn help_and_listing_responses_are_read_and_nothing_else() {
    assert_eq!(
        read(&reading(Intent::ResponseList, 0.9, None, &[])),
        Some(Action::List(None))
    );
    assert_eq!(
        read(&reading(Intent::Help, 0.9, None, &[])),
        Some(Action::Help)
    );
    assert_eq!(read(&reading(Intent::ResponseList, 0.3, None, &[])), None);
    assert_eq!(read(&reading(Intent::Tell, 0.9, None, &[])), None);
}
