use fusionget_core::Language;

/// Bahasa pertama di setelan sistem yang tersedia di FusionGet; selain itu Inggris.
pub fn system() -> Language {
    pick(sys_locale::get_locales())
}

pub fn resolve(language: Language) -> Language {
    match language {
        Language::Auto => system(),
        chosen => chosen,
    }
}

fn pick(locales: impl Iterator<Item = String>) -> Language {
    locales
        .filter_map(|locale| match locale.split(['-', '_', '.']).next() {
            Some("en") => Some(Language::En),
            // `in` adalah kode lama bahasa Indonesia.
            Some("id" | "in") => Some(Language::Id),
            _ => None,
        })
        .next()
        .unwrap_or(Language::En)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_first_available_language() {
        let pick = |locales: &[&str]| pick(locales.iter().map(|l| l.to_string()));
        assert_eq!(pick(&["id-ID", "en-US"]), Language::Id);
        assert_eq!(pick(&["fr-FR", "id_ID.UTF-8", "en"]), Language::Id);
        assert_eq!(pick(&["en-ID", "id"]), Language::En);
        assert_eq!(pick(&["ja-JP"]), Language::En);
        assert_eq!(pick(&[]), Language::En);
    }
}
