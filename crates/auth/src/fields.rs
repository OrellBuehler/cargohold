use cargohold_contracts::{
    Auth, Component, DefaultValue, DefaultValueArgs, Document, DocumentExt, Field, FieldAccessArgs,
    FieldAdmin, FieldComponents, FieldHookArgs, FieldHookOutput, FieldKind, FieldOperation,
    Function, Hook, JsonSchema, Label, ReadHookArgs, Result, SyncFunction, Toggle, ValidateArgs,
    Validity, Value, array, checkbox, date, email, json, now_iso, number, text,
};
use cargohold_fields::validate_username;

use crate::{
    api_key::{MASKED, last_four},
    base_access::{can_access_admin, is_admin_user},
    keyring::Keyring,
    login::LoginOptions,
};

type FieldRule = Function<FieldAccessArgs, bool>;

fn never() -> FieldRule {
    Function::new(|_: FieldAccessArgs| false)
}

fn translated(key: &'static str) -> Label {
    Label::Function(SyncFunction::new(move |i18n: cargohold_contracts::I18n| {
        i18n.t(key)
    }))
}

fn without_input() -> FieldAdmin {
    let mut admin = FieldAdmin::new();
    admin.components = FieldComponents {
        field: Some(Component::Disabled),
        ..FieldComponents::default()
    };
    admin
}

fn internal(field: impl Into<Field>) -> Field {
    let mut field: Field = field.into();
    field.hidden = true;
    field.access.create = Some(never());
    field.access.update = Some(never());
    field
}

fn lowercase(args: FieldHookArgs) -> Option<Value> {
    let text = args.value.as_ref()?.as_str()?;
    (!text.is_empty()).then(|| text.to_lowercase().trim().into())
}

pub fn fields(auth: &Auth, own: &[Field]) -> Vec<Field> {
    login_fields(auth, own).into_iter().map(unchecked).collect()
}

fn login_fields(auth: &Auth, own: &[Field]) -> Vec<Field> {
    let mut fields = Vec::new();
    if auth.use_api_key.is_enabled() {
        fields.extend(api_key_fields(own));
    }
    let has_login_fields = match &auth.disable_local_strategy {
        Toggle::Enabled(disabled) => disabled.enable_fields,
        Toggle::Disabled | Toggle::Unset => true,
    };
    if !has_login_fields {
        return fields;
    }
    fields.extend(login_names(auth));
    fields.extend([
        internal(text("resetPasswordToken")),
        internal(date("resetPasswordExpiration")),
        internal(text("salt")),
        internal(text("hash")),
    ]);
    if auth.forgot_password.min_request_interval > 0 {
        fields.push(internal(date("resetPasswordRequestedAt")));
    }
    if auth.verify.is_enabled() {
        fields.extend(verification_fields());
    }
    if auth.max_login_attempts > 0 {
        fields.push(internal(number("loginAttempts").default_value(0)));
        fields.push(internal(date("lockUntil")));
    }
    if auth.use_sessions {
        fields.push(sessions());
    }
    fields
}

fn unchecked(mut field: Field) -> Field {
    if field.validate.is_none() && !matches!(field.kind, FieldKind::Email(_)) {
        field.validate = Some(Function::new(|_: ValidateArgs| Validity::Valid));
    }
    if let FieldKind::Array(kind) = &mut field.kind {
        kind.fields = kind.fields.drain(..).map(unchecked).collect();
    }
    field
}

fn login_names(auth: &Auth) -> Vec<Field> {
    let options = LoginOptions::of(auth);
    let with_username = auth.login_with_username.get();
    let mut email: Field = email("email")
        .label(translated("general:email"))
        .admin(without_input())
        .before_change(lowercase)
        .into();
    email.required = with_username.is_none_or(|options| options.require_email);
    email.unique = options.email;
    let Some(with_username) = with_username else {
        return vec![email];
    };
    let mut username: Field = text("username")
        .label(translated("authentication:username"))
        .admin(without_input())
        .unique()
        .before_change(lowercase)
        .validate(validate_username)
        .into();
    username.required = with_username.require_username;
    vec![email, username]
}

fn verification_fields() -> [Field; 2] {
    let admins = |args: FieldAccessArgs| is_admin_user(&args.req);
    let forget_token = |args: FieldHookArgs| {
        let is_verified = |doc: Option<&Document>, expected: bool| {
            doc.and_then(|doc| doc.get("_verified")) == Some(&Value::Bool(expected))
        };
        if args.operation == Some(FieldOperation::Update)
            && is_verified(args.data.as_deref(), true)
            && is_verified(args.original_doc.as_deref(), false)
        {
            return Some(Value::Null);
        }
        args.value
    };
    [
        checkbox("_verified")
            .label(translated("authentication:verified"))
            .admin(without_input())
            .create_access(admins)
            .read_access(admins)
            .update_access(admins)
            .into(),
        internal(text("_verificationToken").before_change(forget_token)),
    ]
}

fn sessions() -> Field {
    let is_own = |args: FieldAccessArgs| {
        let user = args.req.user.as_ref().and_then(|user| user.get("id"));
        let own = args.doc.as_ref().and_then(|doc| doc.get("id"));
        user.is_some_and(|id| !id.is_null() && own == Some(id))
    };
    let metadata = JsonSchema {
        file_match: vec!["payload://session-metadata".into()],
        schema: Some(cargohold_contracts::json!({
            "type": ["object", "null"],
            "additionalProperties": true,
        })),
        uri: "payload://session-metadata".into(),
    };
    array("sessions")
        .read_access(is_own)
        .update_access(|_: FieldAccessArgs| false)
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
        .field(json("metadata").json_schema(metadata))
        .into()
}

fn admins_only() -> FieldRule {
    Function::new(|args: FieldAccessArgs| async move {
        if args.req.user.is_none() {
            return Ok(false);
        }
        match can_access_admin(&args.req).await {
            Err(error) if error.is("UnauthorizedError") => Ok(false),
            result => result.map(|()| true),
        }
    })
}

enum GivenKey {
    Missing,
    Removed,
    Text(String),
}

fn given_key(args: &FieldHookArgs) -> GivenKey {
    match args.data.as_ref().and_then(|data| data.get("apiKey")) {
        None => GivenKey::Missing,
        Some(Value::String(key)) if !key.is_empty() => GivenKey::Text(key.clone()),
        Some(_) => GivenKey::Removed,
    }
}

fn encrypt(args: FieldHookArgs) -> Result<FieldHookOutput> {
    if matches!(given_key(&args), GivenKey::Removed) {
        return Ok(FieldHookOutput::value(Value::Null));
    }
    Ok(match args.value.as_ref() {
        None => FieldHookOutput::default(),
        Some(Value::String(key)) if !key.is_empty() => {
            FieldHookOutput::value(Keyring::of(&args.req.cms.config)?.encrypt(key)?)
        }
        Some(_) => FieldHookOutput::value(Value::Null),
    })
}

fn derived(
    name: &'static str,
    derive: fn(&FieldHookArgs, &str) -> Result<String>,
) -> impl Fn(FieldHookArgs) -> Result<FieldHookOutput> {
    move |args| {
        Ok(match given_key(&args) {
            GivenKey::Missing => FieldHookOutput::default().remove_sibling(name),
            GivenKey::Removed => FieldHookOutput::value(Value::Null),
            GivenKey::Text(key) => FieldHookOutput::value(derive(&args, &key)?),
        })
    }
}

fn api_key_fields(own: &[Field]) -> [Field; 3] {
    let own = own
        .iter()
        .find(|field| field.name() == Some("apiKey") && matches!(field.kind, FieldKind::Text(_)));
    let own_access = own.map(|own| own.access.clone()).unwrap_or_default();
    let create = own_access.create.unwrap_or_else(admins_only);
    let update = own_access.update.unwrap_or_else(admins_only);

    let mut key: Field = text("apiKey")
        .label(translated("authentication:apiKey"))
        .admin(without_input())
        .after_read(|_: FieldHookArgs| FieldHookOutput::default().remove_sibling("apiKey"))
        .before_change(encrypt)
        .into();
    let mut last_four_field: Field = text("apiKeyLast4")
        .admin(without_input())
        .before_validate(derived("apiKeyLast4", |_, key| Ok(last_four(key))))
        .into();
    let mut index: Field = text("apiKeyIndex")
        .index()
        .hidden()
        .admin(FieldAdmin::new().disabled(true))
        .after_read(|_: FieldHookArgs| FieldHookOutput::default().remove_sibling("apiKeyIndex"))
        .before_validate(derived("apiKeyIndex", |args, key| {
            Keyring::of(&args.req.cms.config)?.api_key_index(key)
        }))
        .into();
    key.access.read = Some(never());
    last_four_field.access.read = Some(update.clone());
    index.access.read = Some(never());
    let mut fields = [key, last_four_field, index];
    for field in &mut fields {
        field.access.create = Some(create.clone());
        field.access.update = Some(update.clone());
    }
    fields
}

pub fn before_read(auth: &Auth) -> Option<Hook<ReadHookArgs>> {
    if !auth.use_api_key.is_enabled() {
        return None;
    }
    Some(Function::new(|args: ReadHookArgs| {
        let mut doc = args.doc;
        let is_given = |name: &str| doc.text(name).is_some_and(|value| !value.is_empty());
        if is_given("apiKeyIndex") && !is_given("apiKeyLast4") {
            doc.insert("apiKeyLast4".into(), MASKED.into());
        }
        doc.shift_remove("apiKey");
        doc.shift_remove("apiKeyIndex");
        doc
    }))
}
