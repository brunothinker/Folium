use std::collections::HashMap;

/// Simple JSON-backed localization table embedded at compile time.
pub struct I18n {
    strings: HashMap<String, String>,
}

impl I18n {
    /// Loads the locale matching `lang` (`"en"` or `"pt-BR"`), falling back to English.
    pub fn load(lang: &str) -> Self {
        let raw = match lang {
            "pt-BR" | "pt_BR" | "pt" => include_str!("../locales/pt-BR.json"),
            _ => include_str!("../locales/en.json"),
        };
        let strings: HashMap<String, String> =
            serde_json::from_str(raw).unwrap_or_default();
        Self { strings }
    }

    /// Returns the localized string for `key`, or the key itself as fallback.
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.strings
            .get(key)
            .map(String::as_str)
            .unwrap_or(key)
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn locales_have_matching_keys() {
        let en = I18n::load("en");
        let pt = I18n::load("pt-BR");

        let en_keys: BTreeSet<&String> = en.strings.keys().collect();
        let pt_keys: BTreeSet<&String> = pt.strings.keys().collect();

        let missing_in_pt: Vec<_> = en_keys.difference(&pt_keys).collect();
        let missing_in_en: Vec<_> = pt_keys.difference(&en_keys).collect();

        assert!(
            missing_in_pt.is_empty() && missing_in_en.is_empty(),
            "Locale mismatch: missing in pt-BR={missing_in_pt:?}, missing in en={missing_in_en:?}"
        );
    }

    #[test]
    fn missing_key_falls_back_to_key_name() {
        let en = I18n::load("en");
        assert_eq!(en.t("non.existent.key"), "non.existent.key");
    }
}
