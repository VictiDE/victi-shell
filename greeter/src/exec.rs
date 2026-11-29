//! An `Exec=` line of a desktop entry read as the Desktop Entry Specification
//! says: split into words with its quoting, field codes dropped.

/// Splits an `Exec=` value into words, with its quoting, and drops the
/// field codes (`%f`, `%U`, …), which are for file managers; `%%` is a `%`.
pub fn parse_exec(exec: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        None => return Err(format!("an unclosed quote in Exec: {exec}")),
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(e @ ('"' | '`' | '$' | '\\')) => word.push(e),
                            Some(other) => {
                                word.push('\\');
                                word.push(other);
                            }
                            None => return Err(format!("Exec ends inside a quote: {exec}")),
                        },
                        Some(other) => word.push(other),
                    }
                }
            }
            '%' => match chars.next() {
                Some('%') => {
                    word.push('%');
                    in_word = true;
                }
                // A field code: nothing (with `%f` alone as a word, no word).
                Some(_) => {}
                None => return Err(format!("Exec ends with a lone %: {exec}")),
            },
            c if c.is_whitespace() => {
                if in_word || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                in_word = false;
            }
            c => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if in_word || !word.is_empty() {
        words.push(word);
    }
    if words.is_empty() {
        return Err("Exec is empty".to_owned());
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_codes_are_dropped() {
        assert_eq!(parse_exec("firefox %u").unwrap(), ["firefox"]);
        assert_eq!(parse_exec("/usr/bin/gimp-2.10 %U").unwrap(), ["/usr/bin/gimp-2.10"]);
        assert_eq!(parse_exec("app --name=%c %%done").unwrap(), ["app", "--name=", "%done"]);
    }

    #[test]
    fn quotes_group_words() {
        assert_eq!(
            parse_exec(r#"sh -c "echo \"hi there\" \$HOME""#).unwrap(),
            ["sh", "-c", r#"echo "hi there" $HOME"#]
        );
        assert_eq!(
            parse_exec(r#""/opt/My App/run" --x"#).unwrap(),
            ["/opt/My App/run", "--x"]
        );
        assert_eq!(parse_exec(r#"echo """#).unwrap(), ["echo", ""]);
        assert!(parse_exec(r#"echo "open"#).is_err());
        assert!(parse_exec("  ").is_err());
    }
}
