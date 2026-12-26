use std::{any::Any, sync::Arc};

use async_trait::async_trait;
use cargohold_contracts::{
    Component, ComponentConfig, Document, Editor, EditorAdmin, EditorComponents, EditorFeature,
    EditorPanel, Field, JsonSchemas, Label, NodeHooks, NodeRelation, NodeStage, PrepareEditor, Req,
    Result, RichTextArgs, RichTextChange, RichTextEditor, RichTextPopulationArgs, SanitizedConfig,
    ValidateArgs, Validity, Value, json,
};
use cargohold_fields::js::is_truthy;
use cargohold_hooks::populate_rich_text;

use crate::{
    check::{check_tree, check_value},
    feature::{Check, Feature, Loaded, OwnHook, load},
    features::{default_features, instruction_features, options},
    form::fill_defaults,
    markdown::Markdown,
    panel::{SubFields, texts},
    schema::json_schema,
};

pub struct FeaturesArgs {
    pub default_features: Vec<Feature>,
    pub root_features: Vec<Feature>,
}

type Choose = dyn Fn(FeaturesArgs) -> Vec<Feature> + Send + Sync;

#[derive(Clone)]
enum Features {
    Default,
    List(Vec<Feature>),
    Function(Arc<Choose>),
}

options! {
    LexicalAdmin lexical_admin {
        hide_add_block_button: bool,
        hide_draggable_block_element: bool,
        hide_gutter: bool,
        hide_insert_paragraph_at_end: bool,
        placeholder: Label,
    }
}

impl LexicalAdmin {
    fn props(&self) -> Document {
        let flags = [
            ("hideAddBlockButton", self.hide_add_block_button),
            (
                "hideDraggableBlockElement",
                self.hide_draggable_block_element,
            ),
            ("hideGutter", self.hide_gutter),
            (
                "hideInsertParagraphAtEnd",
                self.hide_insert_paragraph_at_end,
            ),
        ];
        let flags = flags.into_iter();
        let mut props: Document = flags
            .filter_map(|(name, flag)| Some((name.into(), flag?.into())))
            .collect();
        if let Some(placeholder) = &self.placeholder {
            props.insert("placeholder".into(), json!(placeholder));
        }
        props
    }
}

#[derive(Clone)]
pub struct Lexical {
    features: Features,
    admin: Option<LexicalAdmin>,
    config: Option<Value>,
    interface_name: Option<String>,
    views: Option<Component>,
    chosen: Vec<Feature>,
    loaded: Loaded,
}

pub fn lexical() -> Lexical {
    Lexical {
        features: Features::Default,
        admin: None,
        config: None,
        interface_name: None,
        views: None,
        chosen: Vec::new(),
        loaded: Loaded::default(),
    }
}

impl Lexical {
    pub fn features(mut self, features: impl IntoIterator<Item = Feature>) -> Self {
        self.features = Features::List(features.into_iter().collect());
        self
    }

    pub fn features_with(
        mut self,
        choose: impl Fn(FeaturesArgs) -> Vec<Feature> + Send + Sync + 'static,
    ) -> Self {
        self.features = Features::Function(Arc::new(choose));
        self
    }

    pub fn feature(mut self, feature: impl Into<Feature>) -> Self {
        match &mut self.features {
            Features::List(features) => features.push(feature.into()),
            _ => self.features = Features::List(vec![feature.into()]),
        }
        self
    }

    pub fn admin(mut self, admin: LexicalAdmin) -> Self {
        self.admin = Some(admin);
        self
    }

    pub fn config(mut self, config: impl Into<Value>) -> Self {
        self.config = Some(config.into());
        self
    }

    pub fn interface_name(mut self, name: impl Into<String>) -> Self {
        self.interface_name = Some(name.into());
        self
    }

    pub fn views(mut self, views: impl Into<Component>) -> Self {
        self.views = Some(views.into());
        self
    }

    fn choose(&self, config: Option<&SanitizedConfig>) -> Vec<Feature> {
        match &self.features {
            Features::Default => default_features(),
            Features::List(features) => features.clone(),
            Features::Function(choose) => {
                let root = config.and_then(|config| config.editor.as_ref());
                let root = root.and_then(|editor| {
                    let editor: &dyn Any = &*editor.0;
                    editor.downcast_ref::<Self>()
                });
                choose(FeaturesArgs {
                    default_features: default_features(),
                    root_features: root.map(|root| root.chosen.clone()).unwrap_or_default(),
                })
            }
        }
    }

    fn markdown(&self) -> Result<Markdown> {
        if self.loaded.features.is_empty() {
            return Ok(load(self.choose(None), None)?.markdown);
        }
        Ok(self.loaded.markdown.clone())
    }

    async fn fill_nested_defaults(&self, req: &Req, nodes: &mut [Value]) {
        let mut open: Vec<&mut Document> = nodes
            .iter_mut()
            .rev()
            .filter_map(Value::as_object_mut)
            .collect();
        while let Some(node) = open.pop() {
            let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
            let checks = self
                .loaded
                .nodes
                .get(kind)
                .map(|node| node.checks.as_slice());
            for check in checks.unwrap_or_default() {
                let (Check::Block(own) | Check::Fields(own) | Check::Upload(own)) = check else {
                    continue;
                };
                let Some(own) = own.pick(node, &req.cms.config) else {
                    continue;
                };
                let Some(Value::Object(fields)) = node.get_mut("fields") else {
                    continue;
                };
                let mut filled = fields.clone();
                fill_defaults(req, own, &mut filled).await;
                for (name, value) in fields.iter_mut() {
                    if let (true, Some(filled)) = (
                        value.is_object() || value.is_array(),
                        filled.shift_remove(name),
                    ) {
                        *value = filled;
                    }
                }
            }
            if let Some(Value::Array(children)) = node.get_mut("children") {
                open.extend(children.iter_mut().rev().filter_map(Value::as_object_mut));
            }
        }
    }
}

async fn run_hooks(hooks: &[OwnHook], mut args: RichTextArgs) -> Result<Option<Value>> {
    let mut hooks = hooks.iter().peekable();
    while let Some(hook) = hooks.next() {
        match hook {
            OwnHook::Change(change) => {
                if let Some(value) = &mut args.value {
                    change(value);
                }
            }
            OwnHook::App(hook) if hooks.peek().is_none() => return hook.call(args).await,
            OwnHook::App(hook) => args.value = hook.call(args.clone()).await?,
        }
    }
    Ok(args.value)
}

#[async_trait]
impl RichTextEditor for Lexical {
    fn name(&self) -> &str {
        "lexical"
    }

    fn components(&self) -> EditorComponents {
        let mut props = Document::new();
        if let Some(admin) = &self.admin {
            props.insert("admin".into(), admin.props().into());
        }
        if let Some(views) = self.views.as_ref().and_then(Component::reference) {
            props.insert("views".into(), views.into());
        }
        EditorComponents {
            cell: "@payloadcms/richtext-lexical/rsc#RscEntryLexicalCell".into(),
            diff: Some("@payloadcms/richtext-lexical/rsc#LexicalDiffComponent".into()),
            field: ComponentConfig {
                path: "@payloadcms/richtext-lexical/rsc#RscEntryLexicalField".into(),
                server_props: Some(props),
                ..ComponentConfig::default()
            }
            .into(),
        }
    }

    fn prepare(&self, args: PrepareEditor<'_>) -> Result<Option<Editor>> {
        let chosen = self.choose(Some(args.config));
        let prepared = Self {
            loaded: load(chosen.clone(), Some(&args))?,
            chosen,
            ..self.clone()
        };
        Ok(Some(prepared.into()))
    }

    fn node_fields<'a>(
        &'a self,
        node: &Document,
        config: &'a SanitizedConfig,
    ) -> Option<&'a [Field]> {
        let own = self.loaded.nodes.get(node.get("type")?.as_str()?)?;
        own.fields.as_ref()?.pick(node, config)
    }

    fn node_relation(&self, node: &Document) -> Option<NodeRelation> {
        let own = self.loaded.nodes.get(node.get("type")?.as_str()?)?;
        let relation = own.relation.as_ref()?;
        let slug = node.get("relationTo")?.as_str()?;
        let is_enabled = relation.slugs.iter().any(|own| own == slug);
        (is_enabled && is_truthy(node.get("value"))).then(|| NodeRelation {
            collection: slug.into(),
            max_depth: relation.max_depth,
        })
    }

    fn node_hooks(&self, stage: NodeStage) -> Option<&NodeHooks> {
        self.loaded.node_hooks.get(&stage)
    }

    fn sub_fields(&self, config: &SanitizedConfig) -> Vec<(String, Vec<Field>)> {
        let features = self.loaded.features.iter();
        features
            .flat_map(|feature| {
                let own = feature.sub_fields.iter().flatten();
                let own = own.flat_map(|own| own.load(config));
                own.map(|(name, fields)| (format!("{}.{name}", feature.key), fields))
            })
            .collect()
    }

    fn panel(&self) -> Option<EditorPanel> {
        let features = self.loaded.features.iter().map(|feature| EditorFeature {
            key: feature.key.clone(),
            client: feature.client.clone(),
            client_props: match &feature.client_props {
                Value::Object(props) => props.clone(),
                _ => Document::new(),
            },
            imports: feature.imports.clone(),
            schemas: feature.sub_fields.as_ref().map(|own| {
                let names = own.iter().flat_map(SubFields::names);
                names
                    .map(|name| format!("{}.{name}", feature.key))
                    .collect()
            }),
        });
        let admin = self.admin.clone().unwrap_or_default();
        Some(EditorPanel {
            admin: EditorAdmin {
                hide_add_block_button: admin.hide_add_block_button.unwrap_or_default(),
                hide_draggable_block_element: admin
                    .hide_draggable_block_element
                    .unwrap_or_default(),
                hide_gutter: admin.hide_gutter.unwrap_or_default(),
                hide_insert_paragraph_at_end: admin
                    .hide_insert_paragraph_at_end
                    .unwrap_or_default(),
                placeholder: admin.placeholder,
            },
            config: self.config.clone(),
            features: features.collect(),
            views: self.views.clone(),
        })
    }

    fn translations(&self, language: &str) -> Document {
        let keys = self.loaded.features.iter().map(|one| one.key.as_str());
        texts(language, keys)
    }

    fn llm_instructions(&self) -> Option<Editor> {
        Some(lexical().features(instruction_features()).into())
    }

    fn json_schema(
        &self,
        schemas: &mut dyn JsonSchemas,
        field: &Field,
        is_required: bool,
    ) -> Result<Value> {
        let name = self.interface_name.as_deref();
        json_schema(&self.loaded, name, schemas, field, is_required)
    }

    fn write_markdown(&self, value: &Value) -> Result<String> {
        self.markdown()?.write(value)
    }

    fn read_markdown(&self, markdown: &str) -> Result<Value> {
        self.markdown()?.read(markdown)
    }

    async fn populate_graphql(&self, args: RichTextPopulationArgs) -> Result<Value> {
        populate_rich_text(args).await
    }

    async fn validate(&self, args: ValidateArgs) -> Result<Validity> {
        check_value(&self.loaded, &args).await
    }

    async fn before_validate(&self, args: RichTextArgs) -> Result<Option<Value>> {
        run_hooks(&self.loaded.hooks.before_validate, args).await
    }

    async fn before_change(&self, mut args: RichTextArgs) -> Result<RichTextChange> {
        check_tree(&self.loaded, args.value.as_ref())?;
        if !args.skip_validation && args.field.validate.is_none() {
            let root = args.value.as_mut().and_then(|value| value.get_mut("root"));
            let nodes = root.and_then(|root| root.get_mut("children")?.as_array_mut());
            if let Some(nodes) = nodes {
                self.fill_nested_defaults(&args.req, nodes).await;
            }
        }
        Ok(RichTextChange {
            value: run_hooks(&self.loaded.hooks.before_change, args).await?,
            errors: Vec::new(),
        })
    }

    async fn after_change(&self, args: RichTextArgs) -> Result<Option<Value>> {
        run_hooks(&self.loaded.hooks.after_change, args).await
    }

    async fn after_read(&self, args: RichTextArgs) -> Result<Option<Value>> {
        run_hooks(&self.loaded.hooks.after_read, args).await
    }
}
