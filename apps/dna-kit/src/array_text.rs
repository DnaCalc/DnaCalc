//! Reads what the engine says of the value of a formula: an array as it is written in a formula, or one value.

/// The values of an answer, an array written as in a formula or one value, row by row. An error gives nothing.
pub fn values(literal: &str) -> Vec<String> {
    typed(literal).into_iter().map(|(value, _)| value).collect()
}

/// The same, each with whether it is text. An error among others is a value like them.
pub fn typed(literal: &str) -> Vec<(String, bool)> {
    let mut rest = literal.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')).unwrap_or(literal);
    let mut values = Vec::new();
    if literal.starts_with('#') {
        return values;
    }
    while !rest.is_empty() {
        if let Some(text) = rest.strip_prefix('"') {
            let mut end = 0;
            while let Some(at) = text[end..].find('"') {
                end += at;
                if !text[end + 1..].starts_with('"') {
                    break;
                }
                end += 2;
            }
            values.push((text[..end].replace("\"\"", "\""), true));
            rest = text.get(end + 1..).unwrap_or_default();
        } else {
            let end = rest.find([',', ';']).unwrap_or(rest.len());
            values.push((rest[..end].to_owned(), false));
            rest = &rest[end..];
        }
        rest = rest.strip_prefix([',', ';']).unwrap_or(rest);
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_keeps_its_commas_and_quotes() {
        assert_eq!(typed("{1,\"a,b\";\"say \"\"no\"\"\",TRUE}"), [
            ("1".into(), false), ("a,b".into(), true), ("say \"no\"".into(), true), ("TRUE".into(), false),
        ]);
        assert_eq!(values("12.5"), ["12.5"]);
        assert!(values("#NAME?").is_empty());
        assert_eq!(values("{#N/A,\"=H1\";#DIV/0!,2}"), ["#N/A", "=H1", "#DIV/0!", "2"]);
    }
}
