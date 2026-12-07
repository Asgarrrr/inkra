//! The identity property (review N-g): a note against itself, with its own reading, numbers as
//! D6 says, on every generator. The one property that calls `numbered`.

use proptest::prelude::*;

use super::numbered;
use crate::list_edit::notes;
use crate::list_edit::oracle::oracle;

/// Whether `numbered` passes `text` against itself.
fn unchanged(text: &str) -> Result<(), TestCaseError> {
    numbered(text, text, &oracle(text).0).map_err(TestCaseError::fail)
}

proptest! {
    #![proptest_config(ProptestConfig {
        max_global_rejects: 4096,
        max_local_rejects: 4096,
        ..ProptestConfig::default()
    })]

    #[test]
    fn a_note_numbers_as_itself_case((text, _) in notes::case()) {
        unchanged(&text)?;
    }

    #[test]
    fn a_note_numbers_as_itself_bullet_case((text, _) in notes::bullet_case()) {
        unchanged(&text)?;
    }

    #[test]
    fn a_note_numbers_as_itself_fallback_case((text, _) in notes::fallback_case()) {
        unchanged(&text)?;
    }

    #[test]
    fn a_note_numbers_as_itself_fallback_case_with_code(
        (text, _) in notes::fallback_case_with_code(),
    ) {
        unchanged(&text)?;
    }

    #[test]
    fn a_note_numbers_as_itself_varied_fallback_case((text, _) in notes::varied_fallback_case()) {
        unchanged(&text)?;
    }

    #[test]
    fn a_note_numbers_as_itself_case_with_blocks((text, _) in notes::case_with_blocks()) {
        unchanged(&text)?;
    }

    #[test]
    fn a_note_numbers_as_itself_varied_case_with_blocks(
        (text, _) in notes::varied_case_with_blocks(),
    ) {
        unchanged(&text)?;
    }

    #[test]
    fn a_note_numbers_as_itself_numbered_case((text, _) in notes::numbered_case()) {
        unchanged(&text)?;
    }
}
