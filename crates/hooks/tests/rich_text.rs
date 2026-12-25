use std::sync::{Arc, Mutex};

use cargohold::{
    AfterChangeFields, AfterReadFields, BeforeChangeFields, BeforeValidateFields, Cms, Collection,
    Component, Config, Create, Document, Editor, EditorComponents, EntityConfig, Field,
    FieldHookArgs, FieldHookOutput, FieldOperation, Function, LocalApi, Locale, Localization,
    Memory, NodeHookArgs, NodeHooks, NodeRelation, NodeStage, PrepareEditor, Req, RequestOptions,
    Result, RichTextEditor, SanitizedConfig, ValidateArgs, Validity, Value, document, json,
    relationship, rich_text, start, text,
};

#[derive(Clone, Default)]
struct Nodes {
    fields: Vec<Field>,
    hooks: Vec<(NodeStage, NodeHooks)>,
}

impl Nodes {
    fn field(mut self, field: impl Into<Field>) -> Self {
        self.fields.push(field.into());
        self
    }

    fn hook(
        mut self,
        stage: NodeStage,
        hook: impl Fn(NodeHookArgs) -> Document + Send + Sync + 'static,
    ) -> Self {
        let hooks = NodeHooks::from([("block".into(), vec![Function::new(hook)])]);
        self.hooks.push((stage, hooks));
        self
    }
}

#[async_trait::async_trait]
impl RichTextEditor for Nodes {
    fn name(&self) -> &str {
        "nodes"
    }

    fn components(&self) -> EditorComponents {
        EditorComponents {
            cell: Component::Disabled,
            diff: None,
            field: Component::Disabled,
        }
    }

    fn prepare(&self, args: PrepareEditor<'_>) -> Result<Option<Editor>> {
        let fields = (args.finish_fields)(self.fields.clone())?;
        Ok(Some(
            Self {
                fields,
                ..self.clone()
            }
            .into(),
        ))
    }

    fn node_fields<'a>(&'a self, node: &Document, _: &'a SanitizedConfig) -> Option<&'a [Field]> {
        (node["type"] == "block").then_some(&self.fields)
    }

    fn node_relation(&self, node: &Document) -> Option<NodeRelation> {
        (node["type"] == "relationship").then(|| NodeRelation {
            collection: node["relationTo"].as_str().unwrap().into(),
            max_depth: None,
        })
    }

    fn node_hooks(&self, stage: NodeStage) -> Option<&NodeHooks> {
        let mut hooks = self.hooks.iter();
        hooks.find(|(own, _)| *own == stage).map(|(_, hooks)| hooks)
    }

    async fn validate(&self, _: ValidateArgs) -> Result<Validity> {
        Ok(Validity::Valid)
    }
}

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

fn body(nodes: impl IntoIterator<Item = Value>) -> Value {
    let nodes: Vec<_> = nodes.into_iter().collect();
    json!({ "root": { "type": "root", "children": [{ "type": "list", "children": nodes }] } })
}

fn nodes(document: &Document) -> &Value {
    &document["body"]["root"]["children"][0]["children"]
}

struct Setup {
    cms: Cms,
    entity: EntityConfig,
}

async fn setup(editor: Nodes, field: impl FnOnce(Editor) -> Field) -> Setup {
    let localization = Localization::new(["en".into(), "de".into()], "en");
    let posts = Collection::new("posts")
        .authorship(false)
        .versions(false)
        .timestamps(false)
        .read_access(|_| true)
        .field(text("title"))
        .field(field(editor.into()));
    let config = Config::new("secret", Memory)
        .localization(localization)
        .collection(posts);
    let cms = start(config).await.unwrap();
    let entity = EntityConfig::Collection(cms.collection("posts").unwrap().clone());
    Setup { cms, entity }
}

fn plain(editor: Editor) -> Field {
    rich_text("body").editor(editor).into()
}

impl Setup {
    fn req(&self, locale: &str) -> Req {
        self.cms.request(RequestOptions {
            locale: Some(Locale::from(locale)),
            ..RequestOptions::default()
        })
    }

    async fn read(&self, locale: &str, depth: i64, doc: Document) -> Document {
        let args = AfterReadFields {
            depth,
            locale: Some(Locale::from(locale)),
            ..AfterReadFields::new(self.entity.clone(), doc)
        };
        let fields = &self.cms.operations.fields;
        fields.after_read(self.req(locale), args).await.unwrap()
    }

    async fn validated(&self, data: Document) -> Document {
        let args = BeforeValidateFields {
            entity: self.entity.clone(),
            id: None,
            data,
            operation: FieldOperation::Create,
            doc: None,
            doc_for_hooks: None,
            draft: false,
            override_access: false,
        };
        let fields = &self.cms.operations.fields;
        let result = fields.before_validate(self.req("en"), args).await;
        result.unwrap().data
    }

    async fn changed(&self, locale: &str, data: Document, stored: Document) -> Result<Document> {
        let args = BeforeChangeFields {
            entity: self.entity.clone(),
            id: None,
            data,
            operation: FieldOperation::Update,
            doc: Arc::new(stored.clone()),
            doc_with_locales: Arc::new(stored),
            draft: false,
            fields_to_validate: None,
            is_validation: false,
            override_access: false,
            skip_hooks: false,
            skip_validation: false,
        };
        let fields = &self.cms.operations.fields;
        let result = fields.before_change(self.req(locale), args).await?;
        Ok(result.data)
    }
}

fn exclaim(args: FieldHookArgs) -> FieldHookOutput {
    match args.value.as_ref().and_then(Value::as_str) {
        Some(value) => FieldHookOutput::value(format!("{value}!")),
        None => FieldHookOutput::default(),
    }
}

#[test]
fn reading_covers_fields_and_documents_in_nodes() {
    run(async {
        let editor = Nodes::default()
            .field(text("open").after_read(exclaim))
            .field(text("secret").read_access(|_| false))
            .field(relationship("post", "posts"))
            .hook(NodeStage::AfterRead, |mut args| {
                args.node.insert("seen".into(), true.into());
                args.node
            })
            .hook(NodeStage::AfterPopulate, |mut args| {
                let title = args.node["fields"]["post"]["title"].clone();
                args.node.insert("linked".into(), title);
                args.node
            });
        let setup = setup(editor, plain).await;
        let first = Create::new("posts", document! { "title": "first" }).override_access(true);
        let first = setup.cms.create(first).await.unwrap();
        let id = &first["id"];
        let stored = document! { "body": body([
            json!({ "type": "block", "fields": { "open": "a", "secret": "b", "post": id } }),
            json!({ "type": "relationship", "relationTo": "posts", "value": id }),
            json!({ "type": "relationship", "relationTo": "posts", "value": "gone" }),
            json!({ "type": "text", "fields": { "open": "a", "secret": "b" } }),
        ]) };

        let shallow = setup.read("en", 0, stored.clone()).await;
        assert_eq!(nodes(&shallow)[1]["value"], *id);
        assert_eq!(nodes(&shallow)[2]["value"], "gone");

        let deep = setup.read("en", 1, stored).await;
        let block = &nodes(&deep)[0];
        assert_eq!(block["seen"], true);
        assert_eq!(block["linked"], "first");
        assert_eq!(block["fields"]["open"], "a!");
        assert_eq!(block["fields"].get("secret"), None);
        assert_eq!(nodes(&deep)[1]["value"]["title"], "first");
        assert_eq!(nodes(&deep)[2]["value"], Value::Null);
        assert_eq!(
            nodes(&deep)[3]["fields"],
            json!({ "open": "a", "secret": "b" })
        );
    });
}

#[test]
fn every_locale_is_read_in_its_own_locale() {
    run(async {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let editor = Nodes::default().field(relationship("post", "posts")).hook(
            NodeStage::AfterPopulate,
            move |args| {
                log.lock()
                    .unwrap()
                    .push(args.locale.unwrap().as_str().to_string());
                args.node
            },
        );
        let localized = |editor| rich_text("body").editor(editor).localized().into();
        let setup = setup(editor, localized).await;
        let block = || body([json!({ "type": "block", "fields": {} })]);
        let stored = document! { "body": { "en": block(), "de": block() } };
        setup.read("all", 1, stored).await;
        assert_eq!(*seen.lock().unwrap(), ["en", "de"]);
    });
}

#[test]
fn changes_run_hooks_and_merge_locales_of_nodes_with_an_id() {
    run(async {
        let below = Nodes::default().field(text("text").before_change(exclaim));
        let editor = Nodes::default()
            .field(text("name").localized())
            .field(text("text").before_change(|args: FieldHookArgs| {
                let previous = args.previous_value.unwrap_or_default();
                FieldHookOutput::value(json!([previous, args.value]))
            }))
            .field(rich_text("nested").editor(below));
        let setup = setup(editor, plain).await;
        let nested = json!({ "root": { "children": [
            { "type": "block", "fields": { "id": "x", "text": "kept" } },
        ] } });
        let block = |id: &str, name: Value, text: &str| {
            json!({ "type": "block", "fields": {
                "id": id, "name": name, "text": text, "nested": nested.clone(),
            } })
        };
        let stored = document! { "body": body([
            block("b", json!({ "en": "two" }), "2"),
            block("a", json!({ "en": "one" }), "1"),
        ]) };
        let data = document! { "body": body([
            block("a", json!("eins"), "3"),
            json!({ "type": "block", "fields": { "text": "4" } }),
        ]) };
        let result = setup.changed("de", data, stored).await.unwrap();
        assert_eq!(
            *nodes(&result),
            json!([
                { "type": "block", "fields": {
                    "id": "a",
                    "name": { "en": "one", "de": "eins" },
                    "text": ["1", "3"],
                    "nested": nested,
                } },
                { "type": "block", "fields": { "text": "4" } },
            ])
        );
    });
}

#[test]
fn errors_in_nodes_stop_the_change() {
    run(async {
        let editor = Nodes::default().field(text("name").required());
        let setup = setup(editor, plain).await;
        let data = document! { "body": body([
            json!({ "type": "block", "id": 7, "fields": {} }),
        ]) };
        let error = setup.changed("en", data, Document::new()).await;
        let data = error.unwrap_err().data.clone().unwrap();
        assert_eq!(data["errors"][0]["path"], "body.name");
        assert_eq!(data["errors"][0]["label"], "Body > Name");
    });
}

#[test]
fn hooks_after_a_change_see_the_previous_node() {
    run(async {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let editor =
            Nodes::default().field(text("text").after_change(move |args: FieldHookArgs| {
                let values = json!([args.previous_value, args.value]);
                log.lock().unwrap().push(values);
                FieldHookOutput::value("lost")
            }));
        let setup = setup(editor, plain).await;
        let doc = |text: &str| {
            document! { "body": body([
                json!({ "type": "block", "fields": { "id": "a", "text": text } }),
            ]) }
        };
        let args = AfterChangeFields {
            entity: setup.entity.clone(),
            data: Arc::new(doc("new")),
            doc: doc("new"),
            previous_doc: Arc::new(doc("old")),
            operation: FieldOperation::Update,
            draft: false,
        };
        let fields = &setup.cms.operations.fields;
        let result = fields.after_change(setup.req("en"), args).await.unwrap();
        assert_eq!(result, doc("new"));
        assert_eq!(*seen.lock().unwrap(), [json!(["old", "new"])]);
    });
}

#[test]
fn defaults_are_only_filled_when_a_node_has_an_early_hook() {
    run(async {
        let plain_editor = Nodes::default().field(text("text").default_value("filled"));
        let hooked = plain_editor
            .clone()
            .hook(NodeStage::BeforeValidate, |args| {
                let mut node = args.node;
                node.insert("early".into(), true.into());
                node
            });
        let data = document! { "body": body([
            json!({ "type": "block", "fields": { "id": "a" } }),
        ]) };
        let result = setup(plain_editor, plain).await;
        let result = result.validated(data.clone()).await;
        assert_eq!(nodes(&result), nodes(&data));

        let result = setup(hooked, plain).await.validated(data).await;
        assert_eq!(
            *nodes(&result),
            json!([{
                "type": "block",
                "fields": { "id": "a", "text": "filled" },
                "early": true,
            }])
        );
    });
}
