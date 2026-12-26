use cargohold_contracts::{Value, json};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Currency {
    pub code: String,
    pub decimals: u32,
    pub label: String,
    pub symbol: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_display: Option<String>,
}

impl Currency {
    pub fn new(code: &str, decimals: u32, label: &str, symbol: &str) -> Self {
        Self {
            code: code.into(),
            decimals,
            label: label.into(),
            symbol: symbol.into(),
            symbol_display: None,
        }
    }

    pub fn eur() -> Self {
        Self::new("EUR", 2, "Euro", "€")
    }

    pub fn gbp() -> Self {
        Self::new("GBP", 2, "British Pound", "£")
    }

    pub fn usd() -> Self {
        Self::new("USD", 2, "US Dollar", "$")
    }

    pub fn symbol_display(mut self, symbol_display: &str) -> Self {
        self.symbol_display = Some(symbol_display.into());
        self
    }

    pub(super) fn price_field(&self) -> String {
        format!("priceIn{}", self.code)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Currencies {
    pub default_currency: String,
    pub supported_currencies: Vec<Currency>,
}

impl Currencies {
    pub fn new(
        default_currency: impl Into<String>,
        supported_currencies: impl IntoIterator<Item = Currency>,
    ) -> Self {
        Self {
            default_currency: default_currency.into(),
            supported_currencies: supported_currencies.into_iter().collect(),
        }
    }

    pub(super) fn supports(&self, code: &str) -> bool {
        let code = code.to_lowercase();
        let mut currencies = self.supported_currencies.iter();
        currencies.any(|currency| currency.code.to_lowercase() == code)
    }

    pub(super) fn only_one(&self) -> bool {
        self.supported_currencies.len() == 1
    }

    pub(super) fn to_value(&self) -> Value {
        json!(self)
    }
}

impl Default for Currencies {
    fn default() -> Self {
        Self::new("USD", [Currency::usd()])
    }
}
