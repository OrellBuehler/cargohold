use std::{collections::HashMap, sync::LazyLock};

use cargohold_contracts::{Error, Result};

use crate::{Js, Pattern, View, pattern};

type Letters = HashMap<String, HashMap<String, String>>;

static LETTERS: LazyLock<Letters> = LazyLock::new(|| {
    serde_json::from_str(include_str!("slug/letters.json")).expect("the list of letters is valid")
});

#[derive(Clone, Debug)]
pub struct Slug<'a> {
    is_lower: bool,
    is_strict: bool,
    is_trimmed: bool,
    locale: String,
    remove: &'a Pattern,
    replacement: String,
}

impl Default for Slug<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> Slug<'a> {
    pub fn new() -> Self {
        Self {
            is_lower: false,
            is_strict: false,
            is_trimmed: true,
            locale: String::new(),
            remove: pattern!(r#"[^\w\s$*_+~.()'"!\-:@]+"#, "g"),
            replacement: "-".into(),
        }
    }

    pub fn locale(mut self, locale: impl Js) -> Self {
        self.locale = locale.to_text();
        self
    }

    pub fn lower(mut self) -> Self {
        self.is_lower = true;
        self
    }

    pub fn remove(mut self, pattern: &'a Pattern) -> Self {
        self.remove = pattern;
        self
    }

    pub fn replacement(mut self, replacement: impl Js) -> Self {
        self.replacement = replacement.to_text();
        self
    }

    pub fn strict(mut self) -> Self {
        self.is_strict = true;
        self
    }

    pub fn untrimmed(mut self) -> Self {
        self.is_trimmed = false;
        self
    }

    pub fn of(&self, text: impl Js) -> Result<String> {
        let View::Text(text) = text.view() else {
            return Err(Error::internal("slugify: string argument expected").with_name("Error"));
        };
        let locales = [self.locale.as_str(), "any"].map(|name| LETTERS.get(name));
        let mut slug = String::new();
        for letter in text.normalized("NFC").to_text().chars() {
            let letter = letter.to_string();
            let mut known = locales.iter().flatten().filter_map(|map| map.get(&letter));
            let by = known.next().unwrap_or(&letter);
            let by = if *by == self.replacement { " " } else { by };
            slug += &by.replaced(self.remove, "").to_text();
        }
        if self.is_strict {
            slug = slug
                .replaced(pattern!(r"[^A-Za-z0-9\s]", "g"), "")
                .to_text();
        }
        if self.is_trimmed {
            slug = slug.trimmed().to_text();
        }
        let slug = slug.replaced(pattern!(r"\s+", "g"), &self.replacement);
        Ok(match self.is_lower {
            true => slug.lower_case().to_text(),
            false => slug.to_text(),
        })
    }
}
