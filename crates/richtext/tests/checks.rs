use std::sync::Arc;

use cargohold::{
    Block, BlocksFilter, Cms, Collection, CollectionAdmin, Config, DisabledIn, Document, Editor,
    EntityConfig, Error, Field, FieldAdmin, FieldKind, FieldOperation, FilterOptionsArgs, Function,
    Memory, RequestOptions, Result, RichTextArgs, ValidateArgs, ValidateEvent, Validity, Value,
    array, blocks, checkbox, collapsible, document, group, number, relationship, rich_text, row,
    select, start, tab, tabs, text, unnamed_tab,
};
use cargohold_richtext::{
    FeaturesArgs, blocks_feature, heading_feature, lexical, link_feature, table_feature,
    upload_feature,
};
use serde_json::from_str;

fn is_text(value: Option<&Value>) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

fn equals(value: Option<&Value>, expected: String) -> Validity {
    match is_text(value) {
        Some(value) if value != expected => "no".into(),
        _ => Validity::Valid,
    }
}

fn word(document: &Document, name: &str) -> String {
    is_text(document.get(name)).unwrap_or_default().into()
}

fn every() -> Block {
    let parts = blocks("parts")
        .block(Block::new("part").field(text("must").required()))
        .block(Block::new("other"))
        .filter_options(BlocksFilter::Function(Function::new(
            |args: FilterOptionsArgs| {
                (word(&args.sibling_data, "title") == "some").then(|| vec!["part".to_string()])
            },
        )));
    let is_b = |args: cargohold::ConditionArgs| word(&args.sibling_data, "kind") == "b";
    let column = DisabledIn {
        column: Some(true),
        ..DisabledIn::default()
    };
    Block::new("every")
        .field(text("title").max_length(5).required())
        .field(number("count").min(1.0).max(3.0))
        .field(select("kind", ["a", "b"]).default_value("a").required())
        .field(checkbox("on").default_value(true).required())
        .field(text("secret").hidden().required())
        .field(text("closed").read_access(|_| false).required())
        .field(
            text("gone")
                .admin(FieldAdmin::new().disabled(true))
                .required(),
        )
        .field(
            text("mostlyGone")
                .admin(FieldAdmin::new().disabled(column))
                .default_value("x")
                .required(),
        )
        .field(
            text("more")
                .admin(FieldAdmin::new().condition(is_b))
                .required(),
        )
        .field(row().field(text("inRow").default_value("x").required()))
        .field(collapsible("c").field(row().field(text("deep").max_length(2))))
        .field(
            group("group")
                .field(text("must").default_value("x").required())
                .field(text("same").validate(|args: ValidateArgs| {
                    let title = word(args.block_data.as_ref().unwrap(), "title");
                    let expected = word(&args.sibling_data, "must") + &title;
                    equals(args.value.as_ref(), expected)
                })),
        )
        .field(
            array("rows")
                .max_rows(2)
                .field(text("must").required())
                .field(array("inner").field(text("short").max_length(1))),
        )
        .field(
            tabs()
                .tab(tab("tab").field(text("must").default_value("x").required()))
                .tab(unnamed_tab("open").field(text("inTab").max_length(2))),
        )
        .field(parts)
        .field(relationship("person", "people"))
        .field(
            relationship("people", ["people", "media"])
                .has_many(true)
                .max_rows(1),
        )
        .field(
            rich_text("text")
                .editor(lexical().feature(heading_feature().enabled_heading_sizes(["h3"]))),
        )
        .field(text("thrown").validate(|args: ValidateArgs| async move {
            match is_text(args.value.as_ref()) {
                Some(_) => Err(Error::internal("x")),
                None => Ok(Validity::Valid),
            }
        }))
        .field(
            text("matches").validate(|args: ValidateArgs| {
                equals(args.value.as_ref(), word(&args.data, "name"))
            }),
        )
}

fn features(args: FeaturesArgs) -> Vec<cargohold_richtext::Feature> {
    let mut features = args.default_features;
    let mention = Block::new("mention").field(text("who").required());
    features.extend([
        heading_feature().enabled_heading_sizes(["h4", "h2"]).into(),
        table_feature(),
        link_feature()
            .fields(|args| {
                let mut fields = args.default_fields;
                fields.push(select("rel", ["a", "b"]).required().into());
                fields
            })
            .into(),
        upload_feature()
            .collection("media", [text("alt").required().into()])
            .into(),
        blocks_feature().block(every()).inline_block(mention).into(),
    ]);
    features
}

async fn cms() -> Cms {
    let without_rich_text = CollectionAdmin::new()
        .enable_rich_text_link(false)
        .enable_rich_text_relationship(false);
    let collections = [
        Collection::new("people").field(text("name")),
        Collection::new("secrets")
            .admin(without_rich_text)
            .field(text("name")),
        Collection::new("media").upload(true).field(text("alt")),
        Collection::new("files").upload(true).field(text("id")),
        Collection::new("posts")
            .field(text("name"))
            .field(rich_text("plain"))
            .field(rich_text("needed").required())
            .field(rich_text("rich").editor(lexical().features_with(features))),
    ];
    let mut config = Config::new("secret", Memory).editor(lexical());
    for collection in collections {
        config = config.collection(collection);
    }
    start(config).await.unwrap()
}

struct Case {
    editor: Editor,
    field: Field,
    data: Document,
    entity: EntityConfig,
}

impl Case {
    fn new(cms: &Cms, name: &str) -> Self {
        let posts = cms.collection("posts").unwrap();
        let mut fields = posts.fields.iter();
        let field = fields.find(|field| field.name() == Some(name)).unwrap();
        let FieldKind::RichText(kind) = &field.kind else {
            panic!("{name} is no rich text");
        };
        Self {
            editor: kind.editor.clone().unwrap(),
            field: field.clone(),
            data: document! { "name": "Ann" },
            entity: EntityConfig::Collection(posts.clone()),
        }
    }

    async fn check(&self, cms: &Cms, value: &Value) -> Result<Validity> {
        let args = ValidateArgs {
            value: Some(value.clone()),
            req: cms.request(RequestOptions::default()),
            field: self.field.clone(),
            entity: Some(self.entity.clone()),
            id: Some(5.into()),
            operation: Some(FieldOperation::Create),
            event: Some(ValidateEvent::Submit),
            override_access: false,
            path: Vec::new(),
            previous_value: None,
            preferences: None,
            data: Arc::new(self.data.clone()),
            sibling_data: self.data.clone().into(),
            block_data: None,
        };
        self.editor.0.validate(args).await
    }

    async fn stored(&self, cms: &Cms, value: Value) -> Value {
        let args = RichTextArgs {
            value: Some(value),
            req: cms.request(RequestOptions::default()),
            field: self.field.clone(),
            entity: self.entity.clone(),
            operation: Some(FieldOperation::Create),
            path: Vec::new(),
            schema_path: Vec::new(),
            index_path: Vec::new(),
            parent_is_localized: false,
            data: None,
            sibling_data: self.data.clone().into(),
            original_doc: None,
            previous_value: None,
            value_with_locales: None,
            current_depth: 0,
            depth: 0,
            draft: false,
            duplicate: false,
            find_many: false,
            flatten_locales: false,
            locale: None,
            fallback_locale: None,
            populate: None,
            override_access: false,
            show_hidden_fields: false,
            skip_validation: false,
            trigger_hooks: true,
            field_label_path: String::new(),
        };
        let change = self.editor.0.before_change(args).await.unwrap();
        change.value.unwrap()
    }
}

#[test]
fn nodes_are_checked_like_in_payload() {
    tokio::runtime::Runtime::new().unwrap().block_on(check());
}

async fn check() {
    let cms = cms().await;
    let mut wrong = Vec::new();
    for line in include_str!("payload/checks.jsonl").lines() {
        let (name, value, answer, stored): (String, Value, Value, Value) = from_str(line).unwrap();
        let case = Case::new(&cms, &name);
        let own = match case.check(&cms, &value).await {
            Ok(Validity::Valid) => true.into(),
            Ok(Validity::Invalid(message)) => message.into(),
            Err(_) => Value::Null,
        };
        if own != answer {
            wrong.push(format!("{value}\n  payload: {answer}\n  own:     {own}"));
        } else if answer == true {
            let own = case.stored(&cms, value.clone()).await;
            if own != stored {
                wrong.push(format!(
                    "{value}\n  payload stores: {stored}\n  own stores:     {own}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
