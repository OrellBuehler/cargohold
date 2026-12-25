use cargohold_contracts::{
    Document, FieldKind, FlattenedField, HookOperation, Req, SanitizedCollection, Select,
    SelectArgs, SelectMode, SyncFunction, Value, Virtual,
};

pub fn select_for(
    collection: &SanitizedCollection,
    operation: HookOperation,
    req: &Req,
    select: Option<Select>,
) -> Option<Select> {
    add_virtual_relations(
        &collection.flattened_fields,
        resolve_select(collection.select.as_ref(), operation, req, select),
    )
}

pub fn resolve_select(
    config: Option<&SyncFunction<SelectArgs, Option<Select>>>,
    operation: HookOperation,
    req: &Req,
    select: Option<Select>,
) -> Option<Select> {
    let Some(config) = config else {
        return select;
    };
    let args = SelectArgs {
        req: req.clone(),
        operation,
        select: select.clone(),
    };
    config.call(args).or(select)
}

pub fn add_virtual_relations(fields: &[FlattenedField], select: Option<Select>) -> Option<Select> {
    let mut select = select?;
    if select.mode() == SelectMode::Exclude {
        return Some(select);
    }
    let mut paths = Vec::new();
    selected_virtual_paths(fields, &select.0, &mut paths);
    for path in paths {
        add_path(&mut select.0, &own_part(fields, path));
    }
    Some(select)
}

fn is_group(field: &FlattenedField) -> bool {
    matches!(field.kind, FieldKind::Group(_) | FieldKind::Tab(_))
}

fn virtual_paths<'a>(fields: &'a [FlattenedField], paths: &mut Vec<&'a str>) {
    for field in fields {
        if let Some(Virtual::Path(path)) = &field.virtual_field {
            paths.push(path);
        } else if is_group(field) {
            virtual_paths(&field.fields, paths);
        }
    }
}

fn selected_virtual_paths<'a>(
    fields: &'a [FlattenedField],
    select: &Document,
    paths: &mut Vec<&'a str>,
) {
    for (name, selected) in select {
        let Some(field) = fields
            .iter()
            .find(|field| field.name() == Some(name.as_str()))
        else {
            continue;
        };
        if let Some(Virtual::Path(path)) = &field.virtual_field {
            paths.push(path);
        } else if is_group(field) {
            match selected {
                Value::Bool(true) => virtual_paths(&field.fields, paths),
                Value::Object(select) => selected_virtual_paths(&field.fields, select, paths),
                _ => {}
            }
        }
    }
}

fn own_part<'a>(fields: &[FlattenedField], path: &'a str) -> Vec<&'a str> {
    let mut own = Vec::new();
    let mut fields = fields;
    for segment in path.split('.') {
        let Some(field) = fields.iter().find(|field| field.name() == Some(segment)) else {
            break;
        };
        own.push(segment);
        if field.relation_to().is_some() {
            break;
        }
        fields = &field.fields;
    }
    own
}

fn add_path(select: &mut Document, path: &[&str]) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut level = select;
    for parent in parents {
        let child = level
            .entry(*parent)
            .or_insert_with(|| Value::Object(Document::new()));
        let Value::Object(child) = child else {
            return;
        };
        level = child;
    }
    level.insert((*last).into(), true.into());
}

pub fn is_selected(select: Option<&Select>, mode: SelectMode, name: &str) -> bool {
    let Some(select) = select else {
        return true;
    };
    match mode {
        SelectMode::Include => match select.0.get(name) {
            None | Some(Value::Null | Value::Bool(false)) => false,
            Some(_) => true,
        },
        SelectMode::Exclude => select.0.get(name) != Some(&Value::Bool(false)),
    }
}

pub fn block_select(
    select: Option<&Value>,
    mode: SelectMode,
    block: &str,
) -> (Option<Value>, SelectMode) {
    let Some(Value::Object(blocks)) = select else {
        return (select.cloned(), mode);
    };
    let own = blocks.get(block).cloned();
    let mut always = Document::new();
    always.insert("id".into(), true.into());
    always.insert("blockType".into(), true.into());
    match (mode, own) {
        (SelectMode::Exclude, Some(Value::Bool(false))) => {
            (Some(always.into()), SelectMode::Include)
        }
        (SelectMode::Include, None | Some(Value::Null | Value::Bool(false))) => {
            (Some(always.into()), mode)
        }
        (SelectMode::Include, Some(Value::Object(mut own))) => {
            own.extend(always);
            (Some(own.into()), mode)
        }
        (_, own) => (own, mode),
    }
}

pub fn draft_select(select: Option<Select>) -> Option<Select> {
    let select = select?;
    let mut version = Document::new();
    if select.mode() == SelectMode::Include {
        version.insert("parent".into(), true.into());
    }
    version.insert("version".into(), select.0.into());
    Some(Select(version))
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{flatten_fields, group, json, relationship, text};

    use super::*;

    fn select(value: Value) -> Select {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn virtual_fields_select_their_relationship() {
        let fields = flatten_fields(&[
            relationship("author", "users").into(),
            text("authorName").virtual_path("author.name").into(),
            group("meta")
                .field(relationship("editor", "users"))
                .field(text("title"))
                .field(text("editorName").virtual_path("meta.editor.name"))
                .into(),
        ]);
        for (given, expected) in [
            (
                json!({ "authorName": true }),
                json!({ "authorName": true, "author": true }),
            ),
            (
                json!({ "meta": { "editorName": true } }),
                json!({ "meta": { "editorName": true, "editor": true } }),
            ),
            (json!({ "meta": true }), json!({ "meta": true })),
            (
                json!({ "meta": { "title": true } }),
                json!({ "meta": { "title": true } }),
            ),
            (json!({ "author": false }), json!({ "author": false })),
        ] {
            let sanitized = add_virtual_relations(&fields, Some(select(given)));
            assert_eq!(sanitized, Some(select(expected)));
        }
    }

    #[test]
    fn unselected_fields_are_known() {
        let given = select(json!({ "title": true, "group": { "text": true } }));
        let include = |name| is_selected(Some(&given), SelectMode::Include, name);
        assert!(include("title") && include("group") && !include("other"));
        let given = select(json!({ "title": false }));
        let exclude = |name| is_selected(Some(&given), SelectMode::Exclude, name);
        assert!(!exclude("title") && exclude("other"));
        assert!(is_selected(None, SelectMode::Include, "title"));
    }

    #[test]
    fn blocks_keep_their_id_and_type() {
        let always = json!({ "id": true, "blockType": true });
        for (given, mode, expected, expected_mode) in [
            (
                json!({ "cta": { "title": true } }),
                SelectMode::Include,
                Some(json!({ "title": true, "id": true, "blockType": true })),
                SelectMode::Include,
            ),
            (
                json!({ "cta": true }),
                SelectMode::Include,
                Some(json!(true)),
                SelectMode::Include,
            ),
            (
                json!({ "other": true }),
                SelectMode::Include,
                Some(always.clone()),
                SelectMode::Include,
            ),
            (
                json!({ "cta": false }),
                SelectMode::Exclude,
                Some(always),
                SelectMode::Include,
            ),
            (
                json!({ "other": false }),
                SelectMode::Exclude,
                None,
                SelectMode::Exclude,
            ),
            (
                json!(true),
                SelectMode::Include,
                Some(json!(true)),
                SelectMode::Include,
            ),
        ] {
            assert_eq!(
                block_select(Some(&given), mode, "cta"),
                (expected, expected_mode),
                "{given}"
            );
        }
    }

    #[test]
    fn drafts_are_selected_inside_the_version() {
        assert_eq!(
            draft_select(Some(select(json!({ "title": true })))),
            Some(select(
                json!({ "parent": true, "version": { "title": true } })
            ))
        );
        assert_eq!(
            draft_select(Some(select(json!({ "title": false })))),
            Some(select(json!({ "version": { "title": false } })))
        );
        assert_eq!(draft_select(None), None);
    }
}
