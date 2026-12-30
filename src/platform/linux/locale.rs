// Locale-aware decimal and grouping separators without mutating the
// process-global C locale.

pub fn locale_number_format() -> (char, char) {
    locale_number_format_for(&current_locale())
}

fn current_locale() -> String {
    for name in ["LC_ALL", "LC_NUMERIC", "LANG"] {
        if let Some(value) = std::env::var_os(name) {
            let value = value.to_string_lossy().trim().to_string();
            if !value.is_empty() {
                return value;
            }
        }
    }
    String::new()
}

pub(crate) fn locale_number_format_for(locale: &str) -> (char, char) {
    let locale = locale.split('@').next().unwrap_or(locale);
    let locale = locale.split('.').next().unwrap_or(locale);
    let language = locale
        .split(['_', '-'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if language.is_empty() || language == "c" || language == "posix" {
        return ('.', ',');
    }
    match language.as_str() {
        // Languages whose default conventions use a comma decimal separator.
        "af" | "bg" | "ca" | "cs" | "da" | "de" | "el" | "es" | "et" | "eu" | "fi" | "fr"
        | "gl" | "hr" | "hu" | "id" | "is" | "it" | "lt" | "lv" | "mk" | "nb" | "nl" | "nn"
        | "no" | "pl" | "pt" | "ro" | "ru" | "sk" | "sl" | "sq" | "sr" | "sv" | "tr" | "uk"
        | "vi" => {
            let grouping = match language.as_str() {
                "fr" | "ru" | "sv" | "pl" | "fi" | "no" | "nb" | "nn" | "cs" | "sk" | "uk"
                | "lv" | "lt" | "bg" => ' ',
                "pt" => '.',
                _ => '.',
            };
            (',', grouping)
        }
        _ => ('.', ','),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_locales() {
        assert_eq!(locale_number_format_for("C"), ('.', ','));
        assert_eq!(locale_number_format_for("POSIX"), ('.', ','));
        assert_eq!(locale_number_format_for("en_US.UTF-8"), ('.', ','));
        assert_eq!(locale_number_format_for("de_DE.UTF-8"), (',', '.'));
        assert_eq!(locale_number_format_for("fr_FR.UTF-8"), (',', ' '));
        assert_eq!(locale_number_format_for("pt_BR.UTF-8"), (',', '.'));
        assert_eq!(locale_number_format_for(""), ('.', ','));
    }
}
