/// Windows-compatible single file or directory names, independent of the host OS.
pub(crate) fn is_portable_filename(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with([' ', '.'])
        || name
            .chars()
            .any(|ch| ch.is_control() || "<>:\"/\\|?*".contains(ch))
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_lowercase();
    !matches!(
        stem.as_str(),
        "con" | "prn" | "aux" | "nul" | "conin$" | "conout$"
    ) && !stem
        .strip_prefix("com")
        .or_else(|| stem.strip_prefix("lpt"))
        .is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_nonportable_windows_names_on_every_platform() {
        for name in [
            "",
            ".",
            "..",
            "con",
            "AUX.md",
            "LPT9",
            "COM¹.md",
            "conout$",
            "C:",
            "foo:bar",
            "a/b",
            "a\\b",
            "a?",
            "trailing.",
            "trailing ",
        ] {
            assert!(!is_portable_filename(name), "{name}");
        }
        for name in [
            "review",
            "review.md",
            "git-review",
            "com10",
            "review changes.md",
            "資料.md",
        ] {
            assert!(is_portable_filename(name), "{name}");
        }
    }
}
