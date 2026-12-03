use crate::Language::Bash;
use crate::TokenClass::{self, Constant, Function, Keyword, Operator, Punctuation, String};
use crate::fixtures::expect;

#[track_caller]
fn check(text: &str, expected: &[(&str, TokenClass)]) {
    expect(Bash, text, expected);
}

#[test]
fn arithmetic_keeps_names_plain_and_takes_no_heredoc() {
    check(
        "echo $(( (a + 1) << 2 ))\nnext",
        &[
            ("echo", Function),
            ("$((", Punctuation),
            ("(", Punctuation),
            ("+", Operator),
            ("1", Constant),
            (")", Punctuation),
            ("<<", Operator),
            ("2", Constant),
            ("))", Punctuation),
            ("next", Function),
        ],
    );
    check(
        "for ((i = 0; i < $n; i++)); do",
        &[
            ("for", Keyword),
            ("((", Punctuation),
            ("=", Operator),
            ("0", Constant),
            (";", Punctuation),
            ("<", Operator),
            ("$", Punctuation),
            (";", Punctuation),
            ("++", Operator),
            ("))", Punctuation),
            (";", Punctuation),
            ("do", Keyword),
        ],
    );
}

#[test]
fn arithmetic_lexes_a_quoted_string_whole() {
    check(
        "echo $(( \"a b\" + 'c d' ))",
        &[
            ("echo", Function),
            ("$((", Punctuation),
            ("\"a b\"", String),
            ("+", Operator),
            ("'c d'", String),
            ("))", Punctuation),
        ],
    );
}

#[test]
fn arithmetic_keeps_a_name_with_digits_plain_and_a_number_whole() {
    check(
        "(( x1 + 42 ))",
        &[
            ("((", Punctuation),
            ("+", Operator),
            ("42", Constant),
            ("))", Punctuation),
        ],
    );
}

#[test]
fn only_a_double_paren_closes_arithmetic() {
    check(
        "(( a ) + b ))",
        &[
            ("((", Punctuation),
            (")", Punctuation),
            ("+", Operator),
            ("))", Punctuation),
        ],
    );
}

#[test]
fn a_command_substitution_inside_arithmetic_lexes_as_a_command() {
    check(
        "echo $(( $(wc -l < f) + 1 ))",
        &[
            ("echo", Function),
            ("$((", Punctuation),
            ("$(", Punctuation),
            ("wc", Function),
            ("-l", Constant),
            ("<", Operator),
            ("f", String),
            (")", Punctuation),
            ("+", Operator),
            ("1", Constant),
            ("))", Punctuation),
        ],
    );
    check(
        "echo $(( `wc -l` * 2 ))",
        &[
            ("echo", Function),
            ("$((", Punctuation),
            ("`", Punctuation),
            ("wc", Function),
            ("-l", Constant),
            ("`", Punctuation),
            ("*", Operator),
            ("2", Constant),
            ("))", Punctuation),
        ],
    );
    check(
        "echo $(( 1 +\n$(wc -l) ))",
        &[
            ("echo", Function),
            ("$((", Punctuation),
            ("1", Constant),
            ("+", Operator),
            ("$(", Punctuation),
            ("wc", Function),
            ("-l", Constant),
            (")", Punctuation),
            ("))", Punctuation),
        ],
    );
}

#[test]
fn arithmetic_inside_a_command_inside_arithmetic_closes_on_its_own_parens() {
    check(
        "echo $(( $(echo $((1 + 2))) * 2 ))",
        &[
            ("echo", Function),
            ("$((", Punctuation),
            ("$(", Punctuation),
            ("echo", Function),
            ("$((", Punctuation),
            ("1", Constant),
            ("+", Operator),
            ("2", Constant),
            ("))", Punctuation),
            (")", Punctuation),
            ("*", Operator),
            ("2", Constant),
            ("))", Punctuation),
        ],
    );
}

#[test]
fn double_parens_open_arithmetic_as_a_command_inside_a_substitution() {
    check(
        "x=`(( n++ )) && date`",
        &[
            ("=", Operator),
            ("`", Punctuation),
            ("((", Punctuation),
            ("++", Operator),
            ("))", Punctuation),
            ("&&", Operator),
            ("date", Function),
            ("`", Punctuation),
        ],
    );
}

#[test]
fn strings_and_braced_parameters_open_no_command_inside_arithmetic() {
    check(
        "echo $(( \"$(a)\" + ${x:-$(b)} )) c",
        &[
            ("echo", Function),
            ("$((", Punctuation),
            ("\"$(a)\"", String),
            ("+", Operator),
            ("${", Punctuation),
            ("}", Punctuation),
            ("))", Punctuation),
            ("c", String),
        ],
    );
}

#[test]
fn arithmetic_nested_past_the_stack_unwinds_for_the_next_lines() {
    for depth in [15, 16] {
        let text = format!(
            "echo $(( {}1{} )) a\n\necho $(( b + 1 ))",
            "(".repeat(depth),
            ")".repeat(depth)
        );
        let mut expected = vec![("echo", Function), ("$((", Punctuation)];
        expected.extend(std::iter::repeat_n(("(", Punctuation), depth));
        expected.push(("1", Constant));
        expected.extend(std::iter::repeat_n((")", Punctuation), depth));
        expected.extend([
            ("))", Punctuation),
            ("a", String),
            ("echo", Function),
            ("$((", Punctuation),
            ("+", Operator),
            ("1", Constant),
            ("))", Punctuation),
        ]);
        check(&text, &expected);
    }
}

#[test]
fn a_dollar_that_starts_no_parameter_stays_plain_in_arithmetic() {
    check(
        "echo $(( 1 + $ ))",
        &[
            ("echo", Function),
            ("$((", Punctuation),
            ("1", Constant),
            ("+", Operator),
            ("))", Punctuation),
        ],
    );
}
