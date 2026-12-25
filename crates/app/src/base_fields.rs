use cargohold_contracts::{
    Auth, DefaultValue, DefaultValueArgs, Field, FieldAccessArgs, FieldAdmin, FieldHookArgs,
    FieldHookOutput, Function, I18n, IntoFunction, Label, SyncFunction, Value, array, date, email,
    json, now_iso, number, relationship, text,
};

fn never() -> Option<Function<FieldAccessArgs, bool>> {
    Some((|_: FieldAccessArgs| async { false }).into_function())
}

pub(crate) fn translated(key: &'static str) -> Label {
    Label::Function(SyncFunction::new(move |i18n: I18n| i18n.t(key)))
}

pub(crate) fn authorship_field(name: &str, users: &[String]) -> Field {
    let label = match name {
        "createdBy" => "general:createdBy",
        _ => "general:updatedBy",
    };
    let mut field: Field = relationship(name, users.to_vec())
        .label(translated(label))
        .max_depth(1)
        .admin(FieldAdmin::new().hidden(true))
        .into();
    field.access.create = never();
    field.access.update = never();
    field
}

pub(crate) fn timestamp_field(name: &str) -> Field {
    let label = match name {
        "createdAt" => "general:createdAt",
        _ => "general:updatedAt",
    };
    date(name)
        .index()
        .label(translated(label))
        .admin(FieldAdmin::new().hidden(true))
        .into()
}

fn internal(mut field: Field) -> Field {
    field.hidden = true;
    field.access.create = never();
    field.access.update = never();
    field
}

pub(crate) fn auth_fields(auth: &Auth) -> Vec<Field> {
    let mut fields: Vec<Field> = vec![
        email("email")
            .label(translated("general:email"))
            .before_change(|args: FieldHookArgs| {
                match args.value.as_ref().and_then(Value::as_str) {
                    Some(email) => FieldHookOutput::value(email.to_lowercase().trim()),
                    None => FieldHookOutput::default(),
                }
            })
            .required()
            .unique()
            .into(),
        internal(text("resetPasswordToken").into()),
        internal(date("resetPasswordExpiration").into()),
        internal(text("salt").into()),
        internal(text("hash").into()),
    ];
    if auth.forgot_password.min_request_interval > 0 {
        fields.push(internal(date("resetPasswordRequestedAt").into()));
    }
    if auth.max_login_attempts > 0 {
        fields.push(internal(number("loginAttempts").default_value(0).into()));
        fields.push(internal(date("lockUntil").into()));
    }
    if auth.use_sessions {
        fields.push(sessions());
    }
    fields
}

fn sessions() -> Field {
    let mut field: Field = array("sessions")
        .read_access(async |args: FieldAccessArgs| {
            let user = args.req.user.as_ref().and_then(|user| user.get("id"));
            let own = args.doc.as_ref().and_then(|doc| doc.get("id"));
            user.is_some_and(|id| !id.is_null() && own == Some(id))
        })
        .admin(FieldAdmin::new().disabled(true))
        .field(text("id").required())
        .field(
            date("createdAt")
                .default_value(DefaultValue::function(|_: DefaultValueArgs| now_iso())),
        )
        .field(date("expiresAt").required())
        .field(number("refreshCount"))
        .field(date("refreshedAt"))
        .field(text("label"))
        .field(text("type"))
        .field(json("metadata"))
        .into();
    field.access.update = never();
    field
}
