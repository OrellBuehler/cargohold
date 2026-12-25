use cargohold_contracts::{
    BlockRef, Collection, Field, FieldKind, Label, Req, SanitizedConfig, Toggle, ValidateArgs,
    Validity, text,
};
use cargohold_fields::{js::is_truthy, validate_password};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Paths {
    pub(crate) path: String,
    pub(crate) schema: String,
    pub(crate) index: String,
}

fn join(parent: &str, separator: char, child: &str) -> String {
    if parent.is_empty() {
        child.into()
    } else {
        format!("{parent}{separator}{child}")
    }
}

fn split_last(path: &str) -> (&str, &str) {
    path.rsplit_once('.').unwrap_or(("", path))
}

pub(crate) fn feature_path(field: &str, name: &str) -> String {
    format!("{field}.lexical_internal_feature.{name}")
}

impl Paths {
    pub(crate) fn root(schema: &str) -> Self {
        Self {
            schema: schema.into(),
            ..Self::default()
        }
    }

    pub(crate) fn of(&self, field: &Field, index: usize) -> Self {
        let parent = match split_last(&self.path) {
            (above, last) if last.starts_with("_index-") => above,
            _ => &self.path,
        };
        if let Some(name) = field.name() {
            return Self {
                path: join(parent, '.', name),
                schema: join(&self.schema, '.', name),
                index: String::new(),
            };
        }
        let index_path = join(&self.index, '-', &index.to_string());
        let own = format!("_index-{index_path}");
        Self {
            path: join(parent, '.', &own),
            schema: if split_last(&self.schema).1.starts_with("_index-") {
                format!("{}-{index}", self.schema)
            } else {
                join(&self.schema, '.', &own)
            },
            index: index_path,
        }
    }

    pub(crate) fn row(&self, index: usize, block: Option<&str>) -> Self {
        Self {
            path: format!("{}.{index}", self.path),
            schema: match block {
                Some(block) => format!("{}.{block}", self.schema),
                None => self.schema.clone(),
            },
            index: String::new(),
        }
    }
}

fn validate_confirmation(args: ValidateArgs) -> Validity {
    if !is_truthy(args.value.as_ref()) {
        return args.req.t("validation:required").into();
    }
    if args.value.as_ref() == args.sibling_data.get("password") {
        Validity::Valid
    } else {
        args.req.t("fields:passwordsDoNotMatch").into()
    }
}

pub(crate) fn auth_fields(req: &Req) -> [Field; 2] {
    let label = |key: &str| Label::from(req.t(key));
    let password = text("password")
        .label(label("general:password"))
        .required()
        .validate(validate_password);
    let confirm = text("confirm-password")
        .label(label("authentication:confirmPassword"))
        .required()
        .validate(validate_confirmation);
    [password.into(), confirm.into()]
}

pub(crate) fn collection_fields(req: &Req, collection: &Collection) -> Vec<Field> {
    let mut fields = collection.fields.clone();
    if let Toggle::Enabled(auth) = &collection.auth
        && !auth.disable_local_strategy.is_enabled()
    {
        fields.extend(auth_fields(req));
    }
    fields
}

pub(crate) enum Schema {
    Field(Field),
    Fields(Vec<Field>),
}

pub(crate) fn find(
    config: &SanitizedConfig,
    fields: &[Field],
    parent: &Paths,
    target: &str,
) -> Option<Schema> {
    for (index, field) in fields.iter().enumerate() {
        let own = parent.of(field, index);
        let Some(rest) = target.strip_prefix(own.schema.as_str()) else {
            continue;
        };
        if rest.is_empty() {
            return Some(Schema::Field(field.clone()));
        }
        let found = match &field.kind {
            FieldKind::Blocks(kind) => kind.blocks.iter().find_map(|block| {
                let block = match block {
                    BlockRef::Slug(slug) => &config.block(slug)?.block,
                    BlockRef::Block(block) => block,
                };
                let schema = format!("{}.{}", own.schema, block.slug);
                if target == schema {
                    return Some(Schema::Fields(block.fields.clone()));
                }
                find(config, &block.fields, &Paths::root(&schema), target)
            }),
            FieldKind::RichText(kind) => {
                let sub_fields = kind.editor.as_ref()?.sub_fields(config);
                sub_fields.into_iter().find_map(|(key, fields)| {
                    let schema = feature_path(&own.schema, &key);
                    if target == schema {
                        return Some(Schema::Fields(fields));
                    }
                    find(config, &fields, &Paths::root(&schema), target)
                })
            }
            _ => {
                let parent = Paths {
                    path: String::new(),
                    ..own
                };
                find(config, field.fields(), &parent, target)
            }
        };
        if found.is_some() {
            return found;
        }
    }
    None
}
