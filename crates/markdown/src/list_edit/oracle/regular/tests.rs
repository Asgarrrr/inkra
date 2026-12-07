//! Which notes are regular: ordered lists that count by one and share one padding.

use super::regular;

#[test]
fn lists_that_count_by_one_are_regular() {
    for text in [
        "",
        "- a\n- b",
        "1. a\n2. b\n3. c",
        "3. a\n4. b",
        "0. a\n1. b",
        "1. a\n   1. b\n   2. c\n2. d",
        "> 9) a\n> 10) b",
    ] {
        assert_eq!(regular(text), Ok(()), "{text:?}");
    }
}

#[test]
fn a_list_that_does_not_count_by_one_is_irregular() {
    for text in [
        "1. a\n1. b",
        "1. a\n3. b",
        "2. a\n1. b",
        "1. a\n   1. b\n   3. c\n2. d",
        "> 1. a\n> 3. b",
        "- a\n  1. b\n  1. c",
    ] {
        assert!(regular(text).is_err(), "{text:?}");
    }
}

/// Each list counts from its own first number: a paragraph or another delimiter starts a new list.
#[test]
fn separate_lists_count_apart() {
    for text in [
        "1. a\n\nb\n\n1. c",
        "1. a\n1) b",
        "5. a\n6. b\n- c\n1. d",
        "1. a\n   1. b\n2. c\n   1. d",
    ] {
        assert_eq!(regular(text), Ok(()), "{text:?}");
    }
}

#[test]
fn one_padding_is_regular() {
    for text in [
        "08. a\n09. b\n10. c",
        "8. a\n9. b\n10. c",
        "098. a\n099. b\n100. c",
    ] {
        assert_eq!(regular(text), Ok(()), "{text:?}");
    }
}

#[test]
fn mixed_padding_is_irregular() {
    for text in ["01. a\n2. b", "9. a\n010. b", "09. a\n10. b\n011. c"] {
        assert!(regular(text).is_err(), "{text:?}");
    }
}
