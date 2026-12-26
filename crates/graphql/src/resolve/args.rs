use cargohold_contracts::{Document, FallbackLocale, Id, Locale, Locales, Req, Sort, Value, Where};

#[derive(Clone, Copy)]
pub struct Args<'a>(pub &'a Document);

impl<'a> Args<'a> {
    pub fn get(self, name: &str) -> Option<&'a Value> {
        self.0.get(name).filter(|value| !value.is_null())
    }

    pub fn flag(self, name: &str) -> Option<bool> {
        self.get(name).and_then(Value::as_bool)
    }

    pub fn is_on(self, name: &str) -> bool {
        self.flag(name) == Some(true)
    }

    pub fn number(self, name: &str) -> Option<i64> {
        self.get(name).and_then(Value::as_i64)
    }

    pub fn text(self, name: &str) -> Option<&'a str> {
        self.get(name).and_then(Value::as_str)
    }

    pub fn id(self) -> Id {
        self.optional_id().unwrap_or_default()
    }

    pub fn optional_id(self) -> Option<Id> {
        self.get("id").and_then(Id::from_value)
    }

    pub fn data(self) -> Option<Document> {
        self.get("data").and_then(Value::as_object).cloned()
    }

    pub fn filter(self) -> Where {
        self.get("where").cloned().unwrap_or_default().into()
    }

    pub fn sort(self) -> Option<Sort> {
        let sort = self.text("sort").filter(|sort| !sort.is_empty())?;
        Some(Sort(sort.split(',').map(Into::into).collect()))
    }

    pub fn paging(self, req: &Req) -> (bool, Option<i64>) {
        let limit = self.number("limit");
        if self.0.get("pagination").is_some_and(Value::is_null) {
            return (req.cms.db.name() != "mongoose", limit.or(Some(0)));
        }
        (self.flag("pagination").unwrap_or(true), limit)
    }

    pub fn pick(self, names: &[&str]) -> Document {
        names
            .iter()
            .filter_map(|name| Some(((*name).into(), self.get(name)?.clone())))
            .collect()
    }

    fn locale(self) -> Option<Locale> {
        let locale = self.text("locale").filter(|locale| !locale.is_empty())?;
        Some(locale.into())
    }

    fn fallback_locale(self) -> Option<FallbackLocale> {
        let locale = self.text("fallbackLocale")?;
        Some(locale)
            .filter(|locale| !locale.is_empty())
            .map(Into::into)
    }

    pub fn localized(self, req: &Req) -> Req {
        let locale = self.locale();
        let fallback_locale = self.fallback_locale();
        if locale.is_none() && fallback_locale.is_none() {
            return req.clone();
        }
        req.with(|parts| {
            parts.locale = locale.or(parts.locale.take());
            parts.fallback_locale = fallback_locale.or(parts.fallback_locale.take());
        })
    }

    pub fn locales(self, req: &Req) -> Option<Locales> {
        req.cms.config.localization.as_ref()?;
        self.locale().or_else(|| req.locale.clone()).map(Into::into)
    }
}
