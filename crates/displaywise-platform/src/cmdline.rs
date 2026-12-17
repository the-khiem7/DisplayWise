//! Windows command line text: splitting a command line into arguments and
//! building one from an executable and arguments. Pure text rules, no OS calls.
//!
//! Building follows the quoting rules of `CommandLineToArgvW`, so an argument
//! list survives a round trip through a command line without any shell.

/// The file name part of a path (after the last `\` or `/`).
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Splits the program token off the front: the program name follows simple
/// rules (quotes only group, backslashes are literal). Returns the program and
/// the rest of the line.
fn split_program(cmd: &str) -> (String, &str) {
    let cmd = cmd.trim_start();
    let mut program = String::new();
    let mut in_quote = false;
    for (i, c) in cmd.char_indices() {
        match c {
            '"' => in_quote = !in_quote,
            ' ' | '\t' if !in_quote => return (program, &cmd[i..]),
            _ => program.push(c),
        }
    }
    (program, "")
}

/// Splits the arguments after the program with the `CommandLineToArgvW` rules.
fn split_arguments(rest: &str) -> Vec<String> {
    let chars: Vec<char> = rest.chars().collect();
    let mut args = Vec::new();
    let mut i = 0;
    loop {
        while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let mut arg = String::new();
        let mut in_quote = false;
        while i < chars.len() {
            let c = chars[i];
            if c == '\\' {
                let mut n = 0;
                while i < chars.len() && chars[i] == '\\' {
                    n += 1;
                    i += 1;
                }
                if i < chars.len() && chars[i] == '"' {
                    arg.extend(std::iter::repeat_n('\\', n / 2));
                    if n % 2 == 1 {
                        arg.push('"');
                        i += 1;
                    }
                } else {
                    arg.extend(std::iter::repeat_n('\\', n));
                }
            } else if c == '"' {
                if in_quote && chars.get(i + 1) == Some(&'"') {
                    arg.push('"');
                    i += 2;
                } else {
                    in_quote = !in_quote;
                    i += 1;
                }
            } else if (c == ' ' || c == '\t') && !in_quote {
                break;
            } else {
                arg.push(c);
                i += 1;
            }
        }
        args.push(arg);
    }
    args
}

/// Splits a full command line into the program and its arguments.
pub fn split_command_line(cmd: &str) -> (String, Vec<String>) {
    let (program, rest) = split_program(cmd);
    (program, split_arguments(rest))
}

/// Quotes one argument so that splitting restores it unchanged.
pub fn quote_arg(arg: &str) -> String {
    let plain = !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{b}', '"']);
    if plain {
        return arg.to_owned();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// Builds a command line: the program in quotes, then every argument quoted
/// when needed.
pub fn build_command_line(exe: &str, args: &[String]) -> String {
    let mut line = format!("\"{exe}\"");
    for arg in args {
        line.push(' ');
        line.push_str(&quote_arg(arg));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_owned()).collect()
    }

    #[test]
    fn file_name_handles_both_separators() {
        assert_eq!(file_name("C:\\Apps\\editor.exe"), "editor.exe");
        assert_eq!(file_name("C:/Apps/editor.exe"), "editor.exe");
        assert_eq!(file_name("editor.exe"), "editor.exe");
        assert_eq!(file_name(""), "");
    }

    #[test]
    fn splits_a_quoted_program_and_arguments() {
        let (p, a) =
            split_command_line("\"C:\\Program Files\\Editor\\editor.exe\" --new \"my file.txt\"");
        assert_eq!(p, "C:\\Program Files\\Editor\\editor.exe");
        assert_eq!(a, s(&["--new", "my file.txt"]));
    }

    #[test]
    fn splits_an_unquoted_program_without_arguments() {
        let (p, a) = split_command_line("  C:\\Apps\\editor.exe  ");
        assert_eq!(p, "C:\\Apps\\editor.exe");
        assert!(a.is_empty());
    }

    #[test]
    fn backslashes_before_quotes_follow_the_rules() {
        let (_, a) = split_command_line("p.exe a\\\\b \"c\\\\\" d\\\"e \"f \"\"g\"\"\"");
        assert_eq!(a, s(&["a\\\\b", "c\\", "d\"e", "f \"g\""]));
    }

    #[test]
    fn quoting_round_trips_difficult_arguments() {
        let args = s(&[
            "plain",
            "with space",
            "",
            "quote\"inside",
            "ends with slash\\",
            "C:\\dir with space\\",
            "tab\there",
            "\\\\server\\share",
            "a\\\"b",
            "unicode \u{e9}\u{4e2d}",
        ]);
        let line = build_command_line("C:\\Program Files\\App\\app.exe", &args);
        let (p, back) = split_command_line(&line);
        assert_eq!(p, "C:\\Program Files\\App\\app.exe");
        assert_eq!(back, args);
    }

    #[test]
    fn plain_arguments_stay_unquoted() {
        assert_eq!(quote_arg("--flag=1"), "--flag=1");
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(build_command_line("a.exe", &[]), "\"a.exe\"");
    }

    #[test]
    fn metacharacters_are_data_not_syntax() {
        let args = s(&["&calc", "a|b", "%PATH%", ">out"]);
        let line = build_command_line("a.exe", &args);
        assert_eq!(split_command_line(&line).1, args);
    }
}
