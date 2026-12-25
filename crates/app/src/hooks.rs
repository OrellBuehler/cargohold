use cargohold_contracts::{Field, FieldHook, FieldHookArgs, FieldHookOutput, FieldKind, Function};

fn text_of(args: &FieldHookArgs) -> Option<&str> {
    args.value
        .as_ref()?
        .as_str()
        .filter(|text| !text.trim().is_empty())
}

fn copy(suffix: impl Fn(&FieldHookArgs) -> String + Send + Sync + 'static) -> FieldHook {
    Function::new(move |args: FieldHookArgs| {
        text_of(&args).map_or_else(FieldHookOutput::default, |text| {
            FieldHookOutput::value(format!("{text} - {}", suffix(&args)))
        })
    })
}

pub(crate) fn set_before_duplicate(field: &mut Field, parent_is_localized: bool) {
    if !field.unique || !field.hooks.before_duplicate.is_empty() {
        return;
    }
    let is_localized = field.localized && !parent_is_localized;
    let hook = match field.kind {
        FieldKind::Email(_)
        | FieldKind::Number(_)
        | FieldKind::Point(_)
        | FieldKind::Relationship(_)
        | FieldKind::Select(_)
        | FieldKind::Upload(_) => Function::new(|_: FieldHookArgs| FieldHookOutput::default()),
        FieldKind::Code(_)
        | FieldKind::Json(_)
        | FieldKind::Slug(_)
        | FieldKind::Text(_)
        | FieldKind::Textarea(_)
            if is_localized =>
        {
            copy(|args| args.req.t("general:copy"))
        }
        FieldKind::Code(_)
        | FieldKind::Json(_)
        | FieldKind::Slug(_)
        | FieldKind::Text(_)
        | FieldKind::Textarea(_) => copy(|_| "Copy".into()),
        _ => return,
    };
    field.hooks.before_duplicate.push(hook);
}
