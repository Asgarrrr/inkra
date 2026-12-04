use crate::Language::Bash;
use crate::TokenClass::{
    self, Comment, Constant, Function, Keyword, Operator, Punctuation, String,
};
use crate::fixtures::{expect, tokens};

#[track_caller]
fn check(text: &str, expected: &[(&str, TokenClass)]) {
    expect(Bash, text, expected);
}

#[test]
fn a_conditional_keeps_its_operands_across_lines_and_substitutions() {
    check(
        "[[ a &&\n b ]] && c",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("&&", Operator),
            ("b", String),
            ("]]", Punctuation),
            ("&&", Operator),
            ("c", Function),
        ],
    );
    check(
        "[[ $(a) == b ]] && c",
        &[
            ("[[", Punctuation),
            ("$(", Punctuation),
            ("a", Function),
            (")", Punctuation),
            ("==", Operator),
            ("b", String),
            ("]]", Punctuation),
            ("&&", Operator),
            ("c", Function),
        ],
    );
}

#[test]
fn a_group_in_a_conditional_takes_comments_and_operands_up_to_its_paren() {
    check(
        "[[ ( -n $a ||\n # the user's override\n -n $b ) ]]\nls",
        &[
            ("[[", Punctuation),
            ("(", Punctuation),
            ("-n", Keyword),
            ("$", Punctuation),
            ("||", Operator),
            ("# the user's override", Comment),
            ("-n", Keyword),
            ("$", Punctuation),
            (")", Punctuation),
            ("]]", Punctuation),
            ("ls", Function),
        ],
    );
}

#[test]
fn a_regex_takes_bars_and_hashes_as_text_up_to_a_blank() {
    check(
        "[[ a =~ b|#c ]] && d",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("=~", Operator),
            ("b", String),
            ("|", String),
            ("#c", String),
            ("]]", Punctuation),
            ("&&", Operator),
            ("d", Function),
        ],
    );
    check(
        "[[ a =~ b #c\n]] && d",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("=~", Operator),
            ("b", String),
            ("#c", Comment),
            ("]]", Punctuation),
            ("&&", Operator),
            ("d", Function),
        ],
    );
}

#[test]
fn a_regex_ends_at_an_operator_a_paren_or_a_line_end() {
    check(
        "[[ ( a =~ b) ]] && [[ a =~ b&&c ]]",
        &[
            ("[[", Punctuation),
            ("(", Punctuation),
            ("a", String),
            ("=~", Operator),
            ("b", String),
            (")", Punctuation),
            ("]]", Punctuation),
            ("&&", Operator),
            ("[[", Punctuation),
            ("a", String),
            ("=~", Operator),
            ("b", String),
            ("&&", Operator),
            ("c", String),
            ("]]", Punctuation),
        ],
    );
    check(
        "[[ a =~ b\n]] && c",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("=~", Operator),
            ("b", String),
            ("]]", Punctuation),
            ("&&", Operator),
            ("c", Function),
        ],
    );
}

#[test]
fn a_paren_in_a_regex_holds_any_text_up_to_its_own_paren() {
    check(
        "if [[ $line =~ ^[[:space:]]*(#|$) ]]; then\n  continue\nfi",
        &[
            ("if", Keyword),
            ("[[", Punctuation),
            ("$", Punctuation),
            ("=~", Operator),
            ("^[[:space:]]*", String),
            ("(", String),
            ("#", String),
            ("|", String),
            ("$", String),
            (")", String),
            ("]]", Punctuation),
            (";", Punctuation),
            ("then", Keyword),
            ("continue", Function),
            ("fi", Keyword),
        ],
    );
    check(
        "[[ a =~ ((b ]]\n# c)|d) ]] && e",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("=~", Operator),
            ("(", String),
            ("(", String),
            ("b", String),
            ("]]", String),
            ("#", String),
            ("c", String),
            (")", String),
            ("|", String),
            ("d", String),
            (")", String),
            ("]]", Punctuation),
            ("&&", Operator),
            ("e", Function),
        ],
    );
    check(
        "[[ a =~ (<b>) ]]",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("=~", Operator),
            ("(", String),
            ("<", String),
            ("b", String),
            (">", String),
            (")", String),
            ("]]", Punctuation),
        ],
    );
}

#[test]
fn a_regex_goes_on_after_a_substitution_inside_it() {
    check(
        "[[ a =~ $(b)(#|c) ]] && d",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("=~", Operator),
            ("$(", Punctuation),
            ("b", Function),
            (")", Punctuation),
            ("(", String),
            ("#", String),
            ("|", String),
            ("c", String),
            (")", String),
            ("]]", Punctuation),
            ("&&", Operator),
            ("d", Function),
        ],
    );
}

#[test]
fn a_word_double_bracket_after_the_regex_operator_closes_the_conditional() {
    check(
        "[[ a == =~ ]] && b",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("==", Operator),
            ("=~", Operator),
            ("]]", Punctuation),
            ("&&", Operator),
            ("b", Function),
        ],
    );
    check(
        "[[ a == =~ ]] && echo yes",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("==", Operator),
            ("=~", Operator),
            ("]]", Punctuation),
            ("&&", Operator),
            ("echo", Function),
            ("yes", String),
        ],
    );
    check(
        "[[ a == =~ ]]\nb",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("==", Operator),
            ("=~", Operator),
            ("]]", Punctuation),
            ("b", Function),
        ],
    );
    check(
        "[[ a =~ ]](b|c) ]] && d",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("=~", Operator),
            ("]]", String),
            ("(", String),
            ("b", String),
            ("|", String),
            ("c", String),
            (")", String),
            ("]]", Punctuation),
            ("&&", Operator),
            ("d", Function),
        ],
    );
    check(
        "[[ a =~ ]]x ]] && b",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("=~", Operator),
            ("]]x", String),
            ("]]", Punctuation),
            ("&&", Operator),
            ("b", Function),
        ],
    );
}

#[test]
fn a_process_substitution_holds_commands_wherever_it_stands() {
    check(
        "[[ -f <(ls | sort) ]] && [ -e >(a | b) ]",
        &[
            ("[[", Punctuation),
            ("-f", Keyword),
            ("<", Operator),
            ("(", Punctuation),
            ("ls", Function),
            ("|", Operator),
            ("sort", Function),
            (")", Punctuation),
            ("]]", Punctuation),
            ("&&", Operator),
            ("[", Punctuation),
            ("-e", Keyword),
            (">", Operator),
            ("(", Punctuation),
            ("a", Function),
            ("|", Operator),
            ("b", Function),
            (")", Punctuation),
            ("]", Punctuation),
        ],
    );
    check(
        "[[ a =~ x<(b)(<(c|d)) ]]",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("=~", Operator),
            ("x", String),
            ("<", Operator),
            ("(", Punctuation),
            ("b", Function),
            (")", Punctuation),
            ("(", String),
            ("<", Operator),
            ("(", Punctuation),
            ("c", Function),
            ("|", Operator),
            ("d", Function),
            (")", Punctuation),
            (")", String),
            ("]]", Punctuation),
        ],
    );
}

#[test]
fn single_brackets_keep_the_command_rules() {
    check(
        "[ a | b ]\n[ a = b ] | c",
        &[
            ("[", Punctuation),
            ("a", String),
            ("|", Operator),
            ("b", Function),
            ("]", String),
            ("[", Punctuation),
            ("a", String),
            ("=", Operator),
            ("b", String),
            ("]", Punctuation),
            ("|", Operator),
            ("c", Function),
        ],
    );
    check(
        "[ a =~ b|c ]",
        &[
            ("[", Punctuation),
            ("a", String),
            ("=~", Operator),
            ("b", String),
            ("|", Operator),
            ("c", Function),
            ("]", String),
        ],
    );
    check(
        "[ ( a | b ) ]",
        &[
            ("[", Punctuation),
            ("(", Punctuation),
            ("a", String),
            ("|", Operator),
            ("b", Function),
            (")", Punctuation),
            ("]", Punctuation),
        ],
    );
}

#[test]
fn a_double_bracket_in_single_brackets_closes_no_conditional() {
    check(
        "[[ $( [ a = ]] ] ) == b ]] && c",
        &[
            ("[[", Punctuation),
            ("$(", Punctuation),
            ("[", Punctuation),
            ("a", String),
            ("=", Operator),
            ("]]", Punctuation),
            ("]", String),
            (")", Punctuation),
            ("==", Operator),
            ("b", String),
            ("]]", Punctuation),
            ("&&", Operator),
            ("c", Function),
        ],
    );
}

#[test]
fn double_brackets_open_a_conditional_only_where_a_command_starts() {
    check(
        "echo [[ a | b\nc",
        &[
            ("echo", Function),
            ("[[", String),
            ("a", String),
            ("|", Operator),
            ("b", Function),
            ("c", Function),
        ],
    );
}

#[test]
fn a_lone_bracket_in_a_conditional_closes_nothing() {
    check(
        "[[ a == ] ]] && b",
        &[
            ("[[", Punctuation),
            ("a", String),
            ("==", Operator),
            ("]", Punctuation),
            ("]]", Punctuation),
            ("&&", Operator),
            ("b", Function),
        ],
    );
}

/// Conditionals that `bash -n` (3.2) accepts as `if CONDITIONAL; then`.
const CONDITIONALS: &[&str] = &[
    "[[ a =~ (b|c) ]]",
    "[[ a =~ b|c ]]",
    "[[ a =~ ^(b|c)+$ ]]",
    "[[ $line =~ ^[[:space:]]*(#|$) ]]",
    "[[ $l =~ a|#b ]]",
    "[[ a =~ (#b) ]]",
    "[[ a =~ ( #b ) ]]",
    "[[ a =~ (b ]] ) ]]",
    "[[ a =~ ( ]] ) ]]",
    "[[ a =~ ( a b ) ]]",
    "[[ a =~ ( ; ) ]]",
    "[[ a =~ ( & ) ]]",
    "[[ a =~ ( < ) ]]",
    "[[ a =~ ( << ) ]]",
    "[[ a =~ ( <<EOF ) ]]",
    "[[ a =~ (\n) ]]",
    "[[ a =~ (b\n# c\n) ]]",
    "[[ a =~ (b|\nc) ]]",
    "[[ a =~ ((b)|c) ]]",
    "[[ a =~ ((b # x)|c) ]]",
    "[[ a =~ () ]]",
    "[[ a =~ ( \"]]\" ) ]]",
    "[[ a =~ ( \")\" ) ]]",
    "[[ a =~ ( ')' ) ]]",
    "[[ a =~ ( \\) ) ]]",
    "[[ a =~ (b)(c) ]]",
    "[[ a =~ (b) ]] && [[ c =~ (d) ]]",
    "[[ a =~ x(b) ]]",
    "[[ a =~ x|(b) ]]",
    "[[ a =~ b #c\n]]",
    "[[ a =~ (b) #c\n]]",
    "[[ a =~ b|#c ]]",
    "[[ a =~ b||c ]]",
    "[[ a =~ |b ]]",
    "[[ a =~ (b|c) && d ]]",
    "[[ a =~ (b|c)&& d ]]",
    "[[ a =~ b&&c ]]",
    "[[ a =~ \"(b\" ]]",
    "[[ a =~ '(b' ]]",
    "[[ a =~ \"b|c\" ]]",
    "[[ a =~ $re ]]",
    "[[ a =~ ${re} ]]",
    "[[ a =~ \\\nb ]]",
    "[[ a =~ x]] ]]",
    "[[ x =~ [(]) ]]",
    "[[ a =~ \\( ]]",
    "[[ a =~ ( $(echo \")\") ) ]]",
    "[[ a =~ ( `echo )` ) ]]",
    "[[ a =~ ($(cmd | other)) ]]",
    "[[ a =~ ($(a\nb)) ]]",
    "[[ a =~ (<(ls | sort)) ]]",
    "[[ a =~ $(cmd x)(b|c) ]]",
    "[[ a =~ $(cmd x)(#|c) ]]",
    "[[ a =~ ^$(echo a)|#foo ]]",
    "[[ a =~ `cmd`(#|c) ]]",
    "[[ a =~ $((1+2))(#) ]]",
    "[[ a =~ \"x\"(#) ]]",
    "[[ a =~ \"x\ny\"(#) ]]",
    "[[ a =~ ${x}(#|y) ]]",
    "[[ a =~ x\\ (#) ]]",
    "[[ ( a =~ b ) ]]",
    "[[ ( a =~ (b) ) ]]",
    "[[ ( a =~ b) ]]",
    "[[ ! a =~ (b) ]]",
    "[[ a =~ (b) || c ]]",
    "[[ a =~ =~ ]]",
    "[[ =~ =~ =~ ]]",
    "[[ a =~ ( ) ]]",
    "[[ a =~ (((x))) ]]",
    "[[ a =~ (x\n\n# y\n'q\n') ]]",
    "[[ a =~ (\"x\ny\") ]]",
    "[[ a =~ ($'\\)') ]]",
    "[[ a =~ ($( (b) )) ]]",
    "[[ a =~ ( # x\n) ]]",
    "[[ ( a ) ]]",
    "[[ ( a == b ) ]]",
    "[[ ( -n $a ||\n # the user's override\n -n $b ) ]]",
    "[[ ( -n $a || # see (x\n -n $b ) ]]",
    "[[ ( -n $a || # say \"hi\n -n $b ) ]]",
    "[[ ( a == b # c\n) ]]",
    "[[ ( a == b ) # c\n]]",
    "[[ ( a#b ) ]]",
    "[[ (a) ]]",
    "[[ ( -f a && ( -z $b || -n $c ) ) ]]",
    "[[ ((a)) ]]",
    "[[ (\na ) ]]",
    "[[ ( a < b ) ]]",
    "[[ ! ( a ) ]]",
    "[[ !( a ) ]]",
    "[[ a && ( b ) ]]",
    "[[ a&&(b) ]]",
    "[[ a == b # c\n]]",
    "[[ a &&# c\n b ]]",
    "[[ a && # c\n b ]]",
    "[[ a ||\n# c\n b ]]",
    "[[ a ||\n # it's\n b ]]",
    "[[ # c\n a ]]",
    "[[ a == b#c ]]",
    "[[ a &&\n\n b ]]",
    "[[ ! # c\n a ]]",
    "[[ -f <(ls | sort) ]]",
    "[[ -e <(a; b) ]]",
    "[[ -f <(a\nb) ]]",
    "[[ -f <(a # x\n) ]]",
    "[[ -f <(cat <<EOF\nx\nEOF\n) ]]",
    "[[ $x == $(a | b) ]]",
    "[[ $(a | b) ]]",
    "[[ $(a\nb) == c ]]",
    "[[ `a | b` == c ]]",
    "[[ \"$(echo \"]]\")\" == x ]]",
    "[[ $( [[ b ]] ) ]]",
    "[[ ( $(a | b) ) ]]",
    "[[ ( `a | b` ) ]]",
    "[[ ( -f <(a | b) ) ]]",
    "[[ ( a == $(b # c\n) ) ]]",
    "[[ $((1+2)) -eq 3 ]]",
    "[[ a -eq $(( (1+2) )) ]]",
    "[[ ${x:-)} == y ]]",
    "[[ `echo )` == y ]]",
    "[[ $(echo \")\") == y ]]",
    "[[ $'a]]' == b ]]",
    "[[ \"]]\" == x ]]",
    "[[ a == \\]] ]]",
    "[[ a == ] ]]",
    "[[ a == [ ]]",
    "[[ a ]] && [[ b ]] || [[ c ]]",
    "[[ a]] ]]",
    "[[a ]]",
    "[[ a =~ b\n]]",
    "[[ a =~ (b)\n]]",
    "[[ a =~ b &&\n c ]]",
    "[[ ( a =~ b\n) ]]",
    "[[ a =~ b\\\nc ]]",
    "[[ a =~ (b)\\\nc ]]",
    "[[ -f a<(b) ]]",
    "[[ a == b<(c) ]]",
    "[[ a < <(b) ]]",
    "[[ <(a) ]]",
    "[[ a =~ <(b) ]]",
    "[[ a =~ x<(b) ]]",
    "[[ a =~ (<(b)) ]]",
    "[[ a =~ (x<(b|c)) ]]",
    "[[ a =~ x>(b) ]]",
    "[[ a =~ ( >(b|c) ) ]]",
    "[[ == ]]",
    "[[ =~ ]]",
    "[[ a == =~ ]]",
    "[[ -n =~ ]]",
    "[[ =~ == a ]]",
    "[[ a && =~ ]]",
    "[[ ( =~ ) ]]",
    "[[ ! =~ ]]",
    "[[ $(a) =~ b ]]",
    "[[ a$(b) =~ (c) ]]",
    "[[ a =~ ]]x ]]",
    "[[ a =~ ]](b|c) ]]",
];

#[test]
fn the_lines_after_a_closed_conditional_lex_as_after_true() {
    let after = |condition: &str| {
        let text = format!("if {condition}; then\n  continue\nfi\necho done | wc -l\nls x # c");
        let end = "if ".len() + condition.len();
        tokens(Bash, &text)
            .into_iter()
            .filter(|&(start, _, _)| start >= end)
            .map(|(start, stop, class)| (start - end, stop - end, class))
            .collect::<Vec<_>>()
    };
    let expected = after("true");
    for condition in CONDITIONALS {
        assert_eq!(after(condition), expected, "{condition:?}");
    }
}

#[test]
fn a_digit_in_a_regex_is_text_and_in_an_operand_a_constant() {
    check(
        "[[ 1 =~ 2 ]]",
        &[
            ("[[", Punctuation),
            ("1", Constant),
            ("=~", Operator),
            ("2", String),
            ("]]", Punctuation),
        ],
    );
}
