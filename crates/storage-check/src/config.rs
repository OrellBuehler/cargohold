use std::sync::Arc;

use cargohold_contracts::{
    ArrayField, Block, BlockRef, BlocksField, CheckboxField, CodeField, CollapsibleField,
    Collection, CollectionVersions, Config, DateField, DbName, DefaultValue, DefaultValueArgs,
    Drafts, EmailField, Error, Field, FieldBase, FieldKind, FlattenedField, Global, GlobalVersions,
    GroupField, IdType, IndexedField, JoinField, JsonField, LocaleConfig, Localization, Memory,
    NumberField, PointField, RadioField, Relation, RelationshipField, RequiredPath, Result,
    RichTextField, RowField, SanitizedCollection, SanitizedConfig, SanitizedIndex, SanitizedJoin,
    SelectField, SlugField, Sort, SyncFunction, TabField, TabsField, TextField, TextareaField,
    UiField, Upload, UploadField, Value, Virtual, json,
};
use cargohold_sql::{Dialect, IdColumn, Options};
use serde::de::DeserializeOwned;

fn invalid(what: &str, value: &Value) -> Error {
    Error::internal(format!("{what}: {value}"))
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().into()
}

pub fn texts(value: &Value) -> Vec<String> {
    list(value).iter().map(text).collect()
}

fn flag(value: &Value) -> bool {
    value.as_bool().unwrap_or_default()
}

fn optional<T: DeserializeOwned>(value: &Value) -> Result<Option<T>> {
    Ok(serde_json::from_value(value.clone())?)
}

fn db_name(value: &Value) -> Option<DbName> {
    match value {
        Value::String(name) => Some(DbName::Name(name.clone())),
        Value::Object(template) => {
            let template = text(&template["template"]);
            Some(DbName::Function(SyncFunction::new(
                move |table: Option<String>| {
                    template.replace('\0', table.as_deref().unwrap_or("undefined"))
                },
            )))
        }
        _ => None,
    }
}

fn relation(value: &Value) -> Relation {
    match value {
        Value::Array(_) => Relation::Many(texts(value)),
        value => Relation::One(text(value)),
    }
}

fn fields(value: &Value) -> Result<Vec<Field>> {
    list(value).iter().map(field).collect()
}

fn block(value: &Value) -> Result<Block> {
    let mut block = Block::new(text(&value["slug"])).fields(fields(&value["fields"])?);
    block.db_name = db_name(&value["dbName"]);
    Ok(block)
}

fn block_ref(value: &Value) -> Result<BlockRef> {
    Ok(match value {
        Value::String(slug) => BlockRef::Slug(slug.clone()),
        value => BlockRef::from(block(value)?),
    })
}

fn field(value: &Value) -> Result<Field> {
    let mut base = FieldBase::new();
    base.name = value["name"].as_str().map(Into::into);
    base.required = flag(&value["required"]);
    base.localized = flag(&value["localized"]);
    base.unique = flag(&value["unique"]);
    base.index = flag(&value["index"]);
    base.custom = optional(&value["custom"])?.unwrap_or_default();
    if value["pickerAppearance"].is_string() {
        base.admin.date = optional(&json!({ "pickerAppearance": value["pickerAppearance"] }))?;
    }
    base.virtual_field = match &value["virtual"] {
        Value::Bool(value) => Some(Virtual::Unstored(*value)),
        Value::String(path) => Some(Virtual::Path(path.clone())),
        _ => None,
    };
    base.default_value = match &value["defaultValue"] {
        Value::Object(default) if default.contains_key("isFunction") => {
            Some(DefaultValue::function(|_: DefaultValueArgs| Value::Null))
        }
        Value::Object(default) => Some(DefaultValue::Value(
            default.get("value").cloned().unwrap_or_default(),
        )),
        _ => None,
    };
    if flag(&value["hasCondition"]) {
        base.admin.condition = Some(SyncFunction::new(|_| true));
    }
    let has_many = flag(&value["hasMany"]);
    let options = || {
        texts(&value["options"])
            .into_iter()
            .map(|one| one.as_str().into())
    };
    let kind = match value["type"].as_str().unwrap_or_default() {
        "array" => FieldKind::Array(ArrayField {
            fields: fields(&value["fields"])?,
            db_name: db_name(&value["dbName"]),
            ..Default::default()
        }),
        "blocks" => FieldKind::Blocks(BlocksField {
            blocks: list(&value["blocks"])
                .iter()
                .map(block_ref)
                .collect::<Result<_>>()?,
            ..Default::default()
        }),
        "checkbox" => CheckboxField::default().into(),
        "code" => CodeField::default().into(),
        "collapsible" => FieldKind::Collapsible(CollapsibleField {
            fields: fields(&value["fields"])?,
        }),
        "date" => DateField {
            timezone: optional(&value["timezone"])?,
        }
        .into(),
        "email" => EmailField::default().into(),
        "group" => FieldKind::Group(GroupField {
            fields: fields(&value["fields"])?,
            ..Default::default()
        }),
        "join" => FieldKind::Join(JoinField {
            collection: relation(&value["collection"]),
            on: text(&value["on"]),
            default_limit: value["defaultLimit"].as_i64(),
            default_sort: sort(&value["defaultSort"])?,
            has_many: value["hasMany"].as_bool(),
            ..Default::default()
        }),
        "json" => JsonField::default().into(),
        "number" => FieldKind::Number(NumberField {
            has_many,
            ..Default::default()
        }),
        "point" => PointField::default().into(),
        "radio" => FieldKind::Radio(RadioField {
            options: options().collect(),
            db_name: db_name(&value["dbName"]),
            enum_name: db_name(&value["enumName"]),
            ..Default::default()
        }),
        "relationship" => FieldKind::Relationship(RelationshipField {
            relation_to: relation(&value["relationTo"]),
            has_many,
            ..Default::default()
        }),
        "richText" => RichTextField::default().into(),
        "row" => FieldKind::Row(RowField {
            fields: fields(&value["fields"])?,
        }),
        "select" => FieldKind::Select(SelectField {
            has_many,
            options: options().collect(),
            db_name: db_name(&value["dbName"]),
            enum_name: db_name(&value["enumName"]),
            ..Default::default()
        }),
        "slug" => SlugField::default().into(),
        "tab" => FieldKind::Tab(TabField {
            fields: fields(&value["fields"])?,
            ..Default::default()
        }),
        "tabs" => FieldKind::Tabs(TabsField {
            tabs: fields(&value["tabs"])?,
        }),
        "text" => FieldKind::Text(TextField {
            has_many,
            ..Default::default()
        }),
        "textarea" => TextareaField::default().into(),
        "ui" => UiField::default().into(),
        "upload" => FieldKind::Upload(UploadField {
            relation_to: relation(&value["relationTo"]),
            has_many,
            ..Default::default()
        }),
        _ => return Err(invalid("Unknown field type", &value["type"])),
    };
    Ok(Field::new(base, kind))
}

fn sort(value: &Value) -> Result<Option<Sort>> {
    if value.is_null() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_value(value.clone())?))
}

fn drafts(value: &Value) -> cargohold_contracts::Toggle<Drafts> {
    if !flag(&value["drafts"]) {
        return false.into();
    }
    Drafts::new().autosave(flag(&value["autosave"])).into()
}

fn at_path<'a>(fields: &'a [FlattenedField], path: &str) -> Option<&'a FlattenedField> {
    let (name, rest) = path
        .split_once('.')
        .map_or((path, None), |(name, rest)| (name, Some(rest)));
    let field = fields.iter().find(|field| field.name() == Some(name))?;
    match rest {
        Some(rest) => at_path(&field.fields, rest),
        None => Some(field),
    }
}

fn collection(value: &Value) -> Result<SanitizedCollection> {
    let mut collection = Collection::new(text(&value["slug"])).fields(fields(&value["fields"])?);
    collection.db_name = db_name(&value["dbName"]);
    collection.default_sort = sort(&value["defaultSort"])?;
    collection.timestamps = flag(&value["timestamps"]);
    let filename_index = texts(&value["filenameCompoundIndex"]);
    if !filename_index.is_empty() {
        collection.upload = Upload::new().filename_compound_index(filename_index).into();
    }
    if value["versions"].is_object() {
        collection.versions = CollectionVersions::new()
            .drafts(drafts(&value["versions"]))
            .into();
    }
    let mut collection = SanitizedCollection::from(collection);
    for join in list(&value["joins"]) {
        let join = SanitizedJoin {
            field: field(&join["field"])?,
            join_path: text(&join["joinPath"]),
            localized_path: None,
            parent_is_localized: false,
            target_field: None,
        };
        let FieldKind::Join(kind) = &join.field.kind else {
            return Err(invalid("Not a join", value));
        };
        match kind.collection.clone() {
            Relation::One(slug) => collection.joins.entry(slug).or_default().push(join),
            Relation::Many(_) => collection.polymorphic_joins.push(join),
        }
    }
    let id = at_path(&collection.flattened_fields, "id");
    collection.custom_id_type = id.map(|field| match field.kind {
        FieldKind::Number(_) => IdType::Number,
        _ => IdType::Text,
    });
    for index in list(&value["indexes"]) {
        let fields = list(&index["fields"]).iter().map(|indexed| {
            let path = text(&indexed["path"]);
            let field = at_path(&collection.flattened_fields, &path);
            Ok(IndexedField {
                field: field
                    .cloned()
                    .ok_or_else(|| invalid("No field for the index", indexed))?,
                localized_path: text(&indexed["localizedPath"]),
                path,
                path_has_localized: flag(&indexed["pathHasLocalized"]),
            })
        });
        let index = SanitizedIndex {
            fields: fields.collect::<Result<_>>()?,
            unique: flag(&index["unique"]),
            require_exists: list(&index["requireExists"])
                .iter()
                .map(|required| RequiredPath {
                    localized_path: text(&required["localizedPath"]),
                    path: text(&required["path"]),
                    path_has_localized: flag(&required["pathHasLocalized"]),
                })
                .collect(),
        };
        collection.sanitized_indexes.push(index);
    }
    Ok(collection)
}

fn global(value: &Value) -> Result<Global> {
    let mut global = Global::new(text(&value["slug"])).fields(fields(&value["fields"])?);
    global.db_name = db_name(&value["dbName"]);
    if value["versions"].is_object() {
        global.versions = GlobalVersions::new()
            .drafts(drafts(&value["versions"]))
            .into();
    }
    Ok(global)
}

pub fn config(value: &Value) -> Result<SanitizedConfig> {
    let mut settings = Config::new("", Memory).settings;
    if value["timezones"].is_object() {
        settings.admin.timezones = serde_json::from_value(value["timezones"].clone())?;
    }
    settings.index_sortable_fields = flag(&value["indexSortableFields"]);
    let localization = &value["localization"];
    if localization.is_object() {
        let locales = texts(&localization["locales"]);
        let locales: Vec<LocaleConfig> = locales.iter().map(|code| code.as_str().into()).collect();
        settings.localization = Some(Localization::new(
            locales,
            text(&localization["defaultLocale"]),
        ));
    }
    Ok(SanitizedConfig {
        settings,
        collections: list(&value["collections"])
            .iter()
            .map(|value| collection(value).map(Arc::new))
            .collect::<Result<_>>()?,
        globals: list(&value["globals"])
            .iter()
            .map(|value| Ok(Arc::new(global(value)?.into())))
            .collect::<Result<_>>()?,
        blocks: list(&value["blocks"])
            .iter()
            .map(|value| Ok(Arc::new(block(value)?.into())))
            .collect::<Result<_>>()?,
    })
}

pub fn options(value: &Value) -> Result<Options> {
    let mut options = Options::new(match value["name"].as_str() {
        Some("sqlite") => Dialect::Sqlite,
        _ => Dialect::Postgres,
    });
    options.auto_increment = flag(&value["autoIncrement"]);
    options.id = match value["idType"].as_str() {
        None | Some("serial" | "number") => IdColumn::Serial,
        Some("uuid") => IdColumn::Uuid,
        Some("uuidv7") => IdColumn::UuidV7,
        Some(_) => return Err(invalid("Unknown ID type", &value["idType"])),
    };
    options.blocks_as_json = flag(&value["blocksAsJSON"]);
    options.schema_name = value["schemaName"].as_str().map(Into::into);
    for (suffix, key) in [
        (&mut options.locales_suffix, "localesSuffix"),
        (&mut options.relations_suffix, "relationshipsSuffix"),
        (&mut options.versions_suffix, "versionsSuffix"),
    ] {
        if let Some(own) = value[key].as_str() {
            *suffix = own.into();
        }
    }
    Ok(options)
}
