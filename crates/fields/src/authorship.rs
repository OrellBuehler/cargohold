use cargohold_contracts::{
    DisabledIn, DocumentExt, EntityConfig, FieldAccessArgs, FieldAdmin, FieldBuilder,
    FieldHookArgs, FieldHookOutput, FieldOperation, I18n, Label, RelationshipField, Req, Toggle,
    Value, json, relationship,
};

const SUBMITTED: &str = "_submittedAuthorshipFields";

pub fn created_by() -> FieldBuilder<RelationshipField> {
    authorship("createdBy", "general:createdBy").before_change(set_created_by)
}

pub fn updated_by() -> FieldBuilder<RelationshipField> {
    authorship("updatedBy", "general:updatedBy").before_change(set_updated_by)
}

fn authorship(name: &'static str, label: &'static str) -> FieldBuilder<RelationshipField> {
    let disabled = DisabledIn {
        bulk_edit: Some(true),
        ..DisabledIn::default()
    };
    let admin = FieldAdmin::new()
        .disabled(Toggle::Enabled(disabled))
        .hidden(true);
    relationship(name, Vec::<String>::new())
        .label(Label::new(move |i18n: I18n| i18n.t(label)))
        .max_depth(1)
        .admin(admin)
        .create_access(|_: FieldAccessArgs| false)
        .update_access(|_: FieldAccessArgs| false)
        .before_validate(record_submitted)
        .before_duplicate(move |_: FieldHookArgs| FieldHookOutput::default().remove_sibling(name))
}

async fn record_submitted(args: FieldHookArgs) -> FieldHookOutput {
    if let Some(name) = args.field.name() {
        let mut submitted = args.req.context.get(SUBMITTED).unwrap_or_else(|| json!({}));
        submitted[name] = args.sibling_data.contains_key(name).into();
        args.req.context.set(SUBMITTED, submitted);
    }
    FieldHookOutput::default()
}

fn given_value(args: &FieldHookArgs, name: &str) -> Option<Option<Value>> {
    let submitted = args.req.context.get(SUBMITTED)?;
    let is_given = args.override_access && submitted[name] == true;
    is_given.then(|| args.data.as_ref()?.get(name).cloned())
}

fn current_user(req: &Req) -> Option<Value> {
    let user = req.user.as_ref()?;
    Some(json!({ "relationTo": user.collection(), "value": user.id()? }))
}

fn output(value: Option<Value>) -> FieldHookOutput {
    FieldHookOutput {
        value,
        ..FieldHookOutput::default()
    }
}

async fn set_updated_by(args: FieldHookArgs) -> FieldHookOutput {
    let given = given_value(&args, "updatedBy");
    output(given.unwrap_or_else(|| current_user(&args.req).or(args.previous_value)))
}

async fn set_created_by(args: FieldHookArgs) -> FieldHookOutput {
    let has_own_operation = args.operation == Some(FieldOperation::Validate)
        || matches!(args.entity, EntityConfig::Global(_));
    let is_new = args.req.context.get("_isNewDoc") == Some(true.into());
    if args.operation != Some(FieldOperation::Create) && !(has_own_operation && is_new) {
        return output(args.previous_value);
    }
    let given = given_value(&args, "createdBy");
    output(given.unwrap_or_else(|| current_user(&args.req).or(args.previous_value)))
}
