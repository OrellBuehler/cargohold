use std::{
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
    },
    time::SystemTime,
};

use cargohold_contracts::{
    Component, DefaultValue, DefaultValueArgs, Field, FieldAdmin, FieldHookArgs, FieldHookOutput,
    I18n, Label, SyncFunction, Value, date, select, text,
};

use crate::fields::disabled_in_bulk_edit;

pub(crate) fn translated(key: &'static str) -> Label {
    Label::Function(SyncFunction::new(move |i18n: I18n| i18n.t(key)))
}

fn hidden() -> FieldAdmin {
    FieldAdmin::new()
        .disabled(disabled_in_bulk_edit())
        .hidden(true)
}

pub(crate) fn timestamp_field(name: &str, label: &'static str) -> Field {
    date(name)
        .index()
        .label(translated(label))
        .admin(hidden())
        .into()
}

pub(crate) fn id_field() -> Field {
    text("id")
        .label("ID")
        .default_value(DefaultValue::function(|_: DefaultValueArgs| object_id()))
        .admin(FieldAdmin::new().hidden(true))
        .before_change(|args: FieldHookArgs| {
            let own = args.value.filter(|value| {
                !matches!(value, Value::Null | Value::Bool(false)) && value.as_str() != Some("")
            });
            FieldHookOutput::value(own.unwrap_or_else(|| object_id().into()))
        })
        .before_duplicate(|_: FieldHookArgs| FieldHookOutput::value(object_id()))
        .into()
}

pub(crate) fn block_name_field() -> Field {
    text("blockName")
        .label("Block Name")
        .admin(FieldAdmin::new().disabled(true))
        .into()
}

pub(crate) fn status_field(is_localized: bool) -> Field {
    let mut field: Field = select(
        "_status",
        [
            ("draft", translated("version:draft")),
            ("published", translated("version:published")),
        ],
    )
    .default_value("draft")
    .index()
    .label(translated("version:status"))
    .admin(FieldAdmin::new().disabled(disabled_in_bulk_edit()))
    .into();
    field.admin.components.field = Some(Component::Disabled);
    field.localized = is_localized;
    field
}

pub fn object_id() -> String {
    static PROCESS: OnceLock<[u8; 5]> = OnceLock::new();
    static COUNTER: OnceLock<AtomicU32> = OnceLock::new();
    let process = PROCESS.get_or_init(random);
    let counter = COUNTER.get_or_init(|| AtomicU32::new(u32::from_be_bytes(random())));
    let seconds = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() & 0xffff_ffff);
    let count = counter.fetch_add(1, Ordering::Relaxed) & 0xff_ffff;
    let process: String = process.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{seconds:08x}{process}{count:06x}")
}

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    let _ = getrandom::fill(&mut bytes);
    bytes
}
