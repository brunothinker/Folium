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
