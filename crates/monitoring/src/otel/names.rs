use std::fmt;

use opentelemetry::trace::TraceContextExt;
use tracing::{
    Subscriber,
    field::{Field, Visit},
    span::{Id, Record},
};
use tracing_subscriber::{Layer, layer::Context, registry::LookupSpan};

#[derive(Default)]
struct Name(Option<String>);

impl Visit for Name {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "otel.name" {
            self.0 = Some(value.into());
        }
    }

    fn record_debug(&mut self, _: &Field, _: &dyn fmt::Debug) {}
}

pub(crate) struct Names;

impl<S> Layer<S> for Names
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_record(&self, id: &Id, record: &Record<'_>, context: Context<'_, S>) {
        let mut name = Name::default();
        record.record(&mut name);
        let current = context.lookup_current().map(|span| span.id());
        if let Some(name) = name.0
            && current.as_ref() == Some(id)
        {
            let context = opentelemetry::Context::current();
            context.span().update_name(name);
        }
    }
}
