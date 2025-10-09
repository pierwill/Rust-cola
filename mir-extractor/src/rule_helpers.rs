use crate::types::{MirFunction, MirPackage};

pub fn collect_matches(lines: &[String], patterns: &[&str]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| patterns.iter().any(|needle| line.contains(needle)))
        .map(|line| line.trim().to_string())
        .collect()
}

pub fn collect_case_insensitive_matches(lines: &[String], patterns: &[&str]) -> Vec<String> {
    let lowered_patterns: Vec<String> = patterns.iter().map(|p| p.to_lowercase()).collect();
    lines
        .iter()
        .filter_map(|line| {
            let lower = line.to_lowercase();
            if lowered_patterns.iter().any(|needle| lower.contains(needle)) {
                Some(line.trim().to_string())
            } else {
                None
            }
        })
        .collect()
}

pub fn extract_octal_literals(line: &str) -> Vec<u32> {
    let mut values = Vec::new();
    let mut search_start = 0;

    while let Some(relative_idx) = line[search_start..].find("0o") {
        let idx = search_start + relative_idx + 2;
        let remainder = &line[idx..];
        let mut digits = String::new();
        let mut consumed = 0;

        for (byte_idx, ch) in remainder.char_indices() {
            match ch {
                '0'..='7' => {
                    digits.push(ch);
                    consumed = byte_idx + ch.len_utf8();
                }
                '_' => {
                    consumed = byte_idx + ch.len_utf8();
                }
                _ => break,
            }
        }

        if !digits.is_empty() {
            if let Ok(value) = u32::from_str_radix(&digits, 8) {
                values.push(value);
            }
        }

        search_start = idx + consumed + 1;
    }

    values
}

pub fn line_has_world_writable_mode(line: &str) -> bool {
    let contains_mode_call = [
        "set_mode(",
        ".mode(",
        "::mode(",
        "from_mode(",
        "::from_mode(",
    ]
    .iter()
    .any(|pattern| line.contains(pattern));

    if !contains_mode_call && !line.contains("GENERIC_ALL") {
        return false;
    }

    if line.contains("GENERIC_ALL") {
        return true;
    }

    extract_octal_literals(line)
        .into_iter()
        .any(|value| (value & 0o022) != 0)
}

pub fn line_contains_md5_usage(line: &str) -> bool {
    let lower = line.to_lowercase();
    let mut search_start = 0;

    while let Some(relative_idx) = lower[search_start..].find("md5") {
        let idx = search_start + relative_idx;

        let mut before_chars = lower[..idx].chars().rev().skip_while(|c| c.is_whitespace());
        let mut after_chars = lower[idx + 3..].chars().skip_while(|c| c.is_whitespace());

        let after_matches = matches!(
            (after_chars.next(), after_chars.next()),
            (Some(':'), Some(':'))
        );

        let before_first = before_chars.next();
        let before_second = before_chars.next();
        let before_matches = matches!((before_first, before_second), (Some(':'), Some(':')));

        if before_matches || after_matches {
            return true;
        }

        search_start = idx + 3;
    }

    false
}

pub fn line_contains_sha1_usage(line: &str) -> bool {
    let lower = line.to_lowercase();
    lower.contains("sha1::") || lower.contains("::sha1")
}

pub fn command_rule_should_skip(function: &MirFunction, package: &MirPackage) -> bool {
    if package.crate_name == "mir-extractor" {
        matches!(
            function.name.as_str(),
            "detect_rustc_version"
                | "run_cargo_rustc"
                | "discover_rustc_targets"
                | "detect_crate_name"
        )
    } else {
        false
    }
}

pub fn text_contains_word_case_insensitive(text: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }

    let target = needle.to_lowercase();
    text.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|token| token == target)
}

pub fn strip_comments(line: &str, in_block_comment: &mut bool) -> String {
    let mut result = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut idx = 0usize;

    while idx < bytes.len() {
        if *in_block_comment {
            if bytes[idx] == b'*' && idx + 1 < bytes.len() && bytes[idx + 1] == b'/' {
                *in_block_comment = false;
                idx += 2;
            } else {
                idx += 1;
            }
            continue;
        }

        if bytes[idx] == b'/' && idx + 1 < bytes.len() {
            match bytes[idx + 1] {
                b'/' => break,
                b'*' => {
                    *in_block_comment = true;
                    idx += 2;
                    continue;
                }
                _ => {}
            }
        }

        result.push(bytes[idx] as char);
        idx += 1;
    }
    result
}

pub struct StringLiteralState {
    in_string: bool,
    in_raw_string: bool,
    backslash_count: usize,
}

pub fn strip_string_literals(
    line: &str,
    state: &mut StringLiteralState,
    in_block_comment: &mut bool,
) -> String {
    let mut sanitized = String::with_capacity(line.len());
    let chars: Vec<char> = line.chars().collect();
    let mut idx = 0;

    while idx < chars.len() {
        if *in_block_comment {
            if idx + 1 < chars.len() && chars[idx] == '*' && chars[idx + 1] == '/' {
                *in_block_comment = false;
                sanitized.push(' ');
                sanitized.push(' ');
                idx += 2;
            } else {
                sanitized.push(' ');
                idx += 1;
            }
            continue;
        }

        if !state.in_string {
            if idx + 1 < chars.len() {
                if chars[idx] == '/' && chars[idx + 1] == '/' {
                    sanitized.push_str(&" ".repeat(chars.len() - idx));
                    break;
                }
                if chars[idx] == '/' && chars[idx + 1] == '*' {
                    *in_block_comment = true;
                    sanitized.push(' ');
                    sanitized.push(' ');
                    idx += 2;
                    continue;
                }
            }

            if chars[idx] == 'r' && idx + 1 < chars.len() && chars[idx + 1] == '#' {
                state.in_string = true;
                state.in_raw_string = true;
                state.backslash_count = 0;

                let mut hash_count = 0;
                let mut scan = idx + 1;
                while scan < chars.len() && chars[scan] == '#' {
                    hash_count += 1;
                    scan += 1;
                }
                if scan < chars.len() && chars[scan] == '"' {
                    state.backslash_count = hash_count;
                    sanitized.push_str(&" ".repeat(scan - idx + 1));
                    idx = scan + 1;
                } else {
                    sanitized.push(chars[idx]);
                    idx += 1;
                }
                continue;
            }

            if chars[idx] == '"' {
                state.in_string = true;
                state.in_raw_string = false;
                state.backslash_count = 0;
                sanitized.push(' ');
                idx += 1;
                continue;
            }

            sanitized.push(chars[idx]);
            idx += 1;
            continue;
        }

        if state.in_raw_string {
            if chars[idx] == '"' {
                let mut hash_count = 0;
                let mut scan = idx + 1;
                while scan < chars.len() && chars[scan] == '#' && hash_count < state.backslash_count
                {
                    hash_count += 1;
                    scan += 1;
                }
                if hash_count == state.backslash_count {
                    state.in_string = false;
                    state.in_raw_string = false;
                    state.backslash_count = 0;
                    sanitized.push_str(&" ".repeat(scan - idx));
                    idx = scan;
                } else {
                    sanitized.push(' ');
                    idx += 1;
                }
            } else {
                sanitized.push(' ');
                idx += 1;
            }
            continue;
        }

        if chars[idx] == '\\' {
            sanitized.push(' ');
            idx += 1;
            if idx < chars.len() {
                sanitized.push(' ');
                idx += 1;
            }
            continue;
        }

        if chars[idx] == '"' {
            state.in_string = false;
            sanitized.push(' ');
            idx += 1;
            continue;
        }

        sanitized.push(' ');
        idx += 1;
    }

    sanitized
}

pub fn collect_sanitized_matches(lines: &[String], patterns: &[&str]) -> Vec<String> {
    let mut string_state = StringLiteralState {
        in_string: false,
        in_raw_string: false,
        backslash_count: 0,
    };
    let mut in_block_comment = false;

    lines
        .iter()
        .filter_map(|line| {
            let sanitized = strip_string_literals(line, &mut string_state, &mut in_block_comment);
            if patterns.iter().any(|needle| sanitized.contains(needle)) {
                Some(line.trim().to_string())
            } else {
                None
            }
        })
        .collect()
}
