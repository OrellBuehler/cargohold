use std::cmp::Ordering;

use icu_collator::{
    CollatorBorrowed, CollatorPreferences,
    options::{CaseLevel, CollatorOptions, Strength},
    preferences::CollationNumericOrdering,
};
use icu_locale_core::Locale;

use crate::{Js, view::View};

#[derive(Clone, Copy, Default)]
pub struct Collator {
    preferences: CollatorPreferences,
    options: CollatorOptions,
}

impl Collator {
    pub fn new(locale: impl Js) -> Self {
        Self {
            preferences: Locale::try_from_str(&locale.to_text())
                .map(|locale| (&locale).into())
                .unwrap_or_default(),
            options: CollatorOptions::default(),
        }
    }

    pub fn numeric(mut self) -> Self {
        self.preferences.numeric_ordering = Some(CollationNumericOrdering::True);
        self
    }

    pub fn sensitivity(mut self, sensitivity: &str) -> Self {
        self.options.strength = Some(match sensitivity {
            "base" | "case" => Strength::Primary,
            "accent" => Strength::Secondary,
            _ => Strength::Tertiary,
        });
        self.options.case_level = (sensitivity == "case").then_some(CaseLevel::On);
        self
    }

    pub fn compare(&self, one: impl Js, two: impl Js) -> f64 {
        if !matches!(one.view(), View::Text(_)) {
            return f64::NAN;
        }
        let (one, two) = (one.to_text(), two.to_text());
        let order = match CollatorBorrowed::try_new(self.preferences, self.options) {
            Ok(rules) => rules.compare(&one, &two),
            Err(_) => one.cmp(&two),
        };
        match order {
            Ordering::Less => -1.0,
            Ordering::Equal => 0.0,
            Ordering::Greater => 1.0,
        }
    }
}
