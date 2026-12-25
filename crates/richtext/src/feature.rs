use std::{collections::HashMap, fmt, sync::Arc};

use cargohold_contracts::{
    BlockRef, Component, Document, Error, Field, Function, IntoFunction, NodeHook, NodeHookArgs,
    NodeHooks, NodeStage, PrepareEditor, Result, RichTextArgs, SanitizedConfig, ValidateArgs,
    Validity, Value,
};
use cargohold_fields::find_block;
use indexmap::IndexMap;

use crate::{
    markdown::{Markdown, Transformer},
    panel::SubFields,
    schema::NodeSchemaArgs,
};

pub type ValueHook = Function<RichTextArgs, Option<Value>>;

#[derive(Clone, Debug)]
pub(crate) enum OwnHook {
    App(ValueHook),
    Change(fn(&mut Value)),
}

#[derive(Clone, Debug)]
pub struct NodeValidateArgs {
    pub node: Document,
    pub options: ValidateArgs,
}

#[derive(Clone, Debug)]
pub(crate) enum NodeFields {
    Same(Arc<[Field]>),
    ByRelation(Arc<HashMap<String, Vec<Field>>>),
    Blocks(Arc<[BlockRef]>),
}

impl NodeFields {
    pub fn pick<'a>(&'a self, node: &Document, config: &'a SanitizedConfig) -> Option<&'a [Field]> {
        match self {
            Self::Same(fields) => Some(fields),
            Self::ByRelation(fields) => {
                let slug = node.get("relationTo")?.as_str()?;
                fields.get(slug).map(Vec::as_slice)
            }
            Self::Blocks(blocks) => {
                let block = find_block(config, blocks, node.get("fields")?.as_object()?)?;
                Some(&block.fields)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RelatedTo {
    pub slugs: Vec<String>,
    pub filter: Document,
    pub max_depth: Option<i64>,
}

#[derive(Clone, Debug)]
pub(crate) enum Check {
    App(Function<NodeValidateArgs, Validity>),
    Block(NodeFields),
    Fields(NodeFields),
    Heading(Vec<String>),
    List,
    ListItem,
    Relation,
    TableCell,
    Upload(NodeFields),
}

type SchemaFn = dyn Fn(&mut NodeSchemaArgs<'_>) -> Result<Value> + Send + Sync;

#[derive(Clone)]
pub(crate) struct NodeSchema(pub Arc<SchemaFn>);

impl fmt::Debug for NodeSchema {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("NodeSchema")
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub(crate) kind: String,
    pub(crate) unless: &'static [&'static str],
    pub(crate) unfinished: Vec<Field>,
    pub(crate) fields: Option<NodeFields>,
    pub(crate) relation: Option<RelatedTo>,
    pub(crate) checks: Vec<Check>,
    pub(crate) hooks: Vec<(NodeStage, NodeHook)>,
    pub(crate) schema: Option<NodeSchema>,
}

impl Node {
    pub fn new(kind: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            unless: &[],
            unfinished: Vec::new(),
            fields: None,
            relation: None,
            checks: Vec::new(),
            hooks: Vec::new(),
            schema: None,
        }
    }

    pub fn json_schema(
        mut self,
        schema: impl Fn(&mut NodeSchemaArgs<'_>) -> Result<Value> + Send + Sync + 'static,
    ) -> Self {
        self.schema = Some(NodeSchema(Arc::new(schema)));
        self
    }

    pub fn field(mut self, field: impl Into<Field>) -> Self {
        self.unfinished.push(field.into());
        self
    }

    pub fn validate<M>(
        mut self,
        validate: impl IntoFunction<NodeValidateArgs, Validity, M>,
    ) -> Self {
        self.checks.push(Check::App(validate.into_function()));
        self
    }

    pub fn hook<M>(
        mut self,
        stage: NodeStage,
        hook: impl IntoFunction<NodeHookArgs, Option<Document>, M>,
    ) -> Self {
        self.hooks.push((stage, hook.into_function()));
        self
    }

    pub(crate) fn check(mut self, check: Check) -> Self {
        self.checks.push(check);
        self
    }

    pub(crate) fn unless(mut self, features: &'static [&'static str]) -> Self {
        self.unless = features;
        self
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Hooks {
    pub before_validate: Vec<OwnHook>,
    pub before_change: Vec<OwnHook>,
    pub after_change: Vec<OwnHook>,
    pub after_read: Vec<OwnHook>,
}

type Finish = dyn Fn(Feature, &PrepareEditor<'_>) -> Result<Feature> + Send + Sync;

#[derive(Clone)]
pub struct Feature {
    pub(crate) key: String,
    pub(crate) dependencies: Vec<String>,
    pub(crate) soft_dependencies: Vec<String>,
    pub(crate) client: Option<Component>,
    pub(crate) client_props: Value,
    pub(crate) hooks: Hooks,
    pub(crate) nodes: Vec<Node>,
    pub(crate) imports: IndexMap<String, Component>,
    pub(crate) sub_fields: Option<Vec<SubFields>>,
    pub(crate) markdown: Vec<Transformer>,
    finish: Option<Arc<Finish>>,
}

macro_rules! value_hooks {
    ($($hook:ident)+) => {
        $(pub fn $hook<M>(mut self, hook: impl IntoFunction<RichTextArgs, Option<Value>, M>) -> Self {
            self.hooks.$hook.push(OwnHook::App(hook.into_function()));
            self
        })+
    };
}

macro_rules! dependencies {
    ($($kind:ident -> $list:ident)+) => {
        $(pub fn $kind(mut self, key: impl Into<String>) -> Self {
            self.$list.push(key.into());
            self
        })+
    };
}

impl Feature {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            dependencies: Vec::new(),
            soft_dependencies: Vec::new(),
            client: None,
            client_props: Value::Null,
            hooks: Hooks::default(),
            nodes: Vec::new(),
            imports: IndexMap::new(),
            sub_fields: None,
            markdown: Vec::new(),
            finish: None,
        }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn client(mut self, component: impl Into<Component>) -> Self {
        self.client = Some(component.into());
        self
    }

    pub fn component_import(
        mut self,
        name: impl Into<String>,
        component: impl Into<Component>,
    ) -> Self {
        self.imports.insert(name.into(), component.into());
        self
    }

    pub fn client_props(mut self, props: impl Into<Value>) -> Self {
        self.client_props = props.into();
        self
    }

    pub fn node(mut self, node: Node) -> Self {
        self.nodes.push(node);
        self
    }

    value_hooks! { before_validate before_change after_change after_read }

    dependencies! {
        depends_on -> dependencies
        loads_after_if_present -> soft_dependencies
    }

    pub(crate) fn has_sub_fields(mut self) -> Self {
        self.sub_fields.get_or_insert_default();
        self
    }

    pub(crate) fn sub_fields(mut self, fields: SubFields) -> Self {
        self.sub_fields.get_or_insert_default().push(fields);
        self
    }

    pub(crate) fn markdown(mut self, transformers: impl IntoIterator<Item = Transformer>) -> Self {
        self.markdown.extend(transformers);
        self
    }

    pub(crate) fn finish_with(
        mut self,
        finish: impl Fn(Self, &PrepareEditor<'_>) -> Result<Self> + Send + Sync + 'static,
    ) -> Self {
        self.finish = Some(Arc::new(finish));
        self
    }
}

pub(crate) fn wrong(message: impl Into<String>) -> Error {
    Error::configuration("Error", message)
}

fn sort(features: Vec<Feature>) -> Result<Vec<Feature>> {
    struct Sorting {
        features: IndexMap<String, Option<Feature>>,
        sorted: Vec<Feature>,
    }

    impl Sorting {
        fn visit(&mut self, key: &str) -> Result<()> {
            let Some(slot) = self.features.get_mut(key) else {
                return Err(wrong(format!(
                    "Feature key {key} is not present in the dependency graph."
                )));
            };
            let Some(feature) = slot.take() else {
                return Ok(());
            };
            let soft = feature.soft_dependencies.iter();
            let soft = soft.filter(|key| self.features.contains_key(*key));
            let below: Vec<_> = feature.dependencies.iter().chain(soft).cloned().collect();
            for key in below {
                self.visit(&key)?;
            }
            self.sorted.push(feature);
            Ok(())
        }
    }

    let mut unique = IndexMap::new();
    for feature in features {
        unique.shift_remove(&feature.key);
        unique.insert(feature.key.clone(), Some(feature));
    }
    let keys: Vec<_> = unique.keys().cloned().collect();
    let mut sorting = Sorting {
        features: unique,
        sorted: Vec::new(),
    };
    for key in keys {
        sorting.visit(&key)?;
    }
    sorting.sorted.reverse();
    Ok(sorting.sorted)
}

#[derive(Clone, Default)]
pub(crate) struct Loaded {
    pub features: Vec<Feature>,
    pub hooks: Hooks,
    pub node_hooks: HashMap<NodeStage, NodeHooks>,
    pub nodes: HashMap<String, Node>,
    pub markdown: Markdown,
}

pub(crate) fn load(features: Vec<Feature>, args: Option<&PrepareEditor<'_>>) -> Result<Loaded> {
    let features = sort(features)?;
    let keys: Vec<_> = features.iter().map(|one| one.key.clone()).collect();
    let mut loaded = Loaded::default();
    for mut feature in features {
        if let (Some(args), Some(finish)) = (args, feature.finish.take()) {
            feature = finish(feature, args)?;
        }
        feature.nodes.retain(|node| {
            !node
                .unless
                .iter()
                .any(|key| keys.iter().any(|own| own == key))
        });
        for node in &mut feature.nodes {
            if let (Some(args), false) = (args, node.unfinished.is_empty()) {
                let fields = (args.finish_fields)(std::mem::take(&mut node.unfinished))?;
                node.fields = Some(NodeFields::Same(fields.into()));
            }
        }
        for node in &feature.nodes {
            let kind = &node.kind;
            if loaded.nodes.contains_key(kind) {
                return Err(wrong(format!(
                    "Lexical editor config: node type \"{kind}\" was registered more than once (feature \"{}\"). Each lexical node type may only be registered by a single feature.",
                    feature.key
                )));
            }
            for (stage, hook) in &node.hooks {
                let hooks = loaded.node_hooks.entry(*stage).or_default();
                hooks.entry(kind.clone()).or_default().push(hook.clone());
            }
            loaded.nodes.insert(kind.clone(), node.clone());
        }
        let own = &feature.hooks;
        let all = &mut loaded.hooks;
        all.before_validate.extend_from_slice(&own.before_validate);
        all.before_change.extend_from_slice(&own.before_change);
        all.after_change.extend_from_slice(&own.after_change);
        all.after_read.extend_from_slice(&own.after_read);
        loaded.features.push(feature);
    }
    let has_italic = keys.iter().any(|key| key == "italic");
    let transformers = loaded.features.iter().flat_map(|one| &one.markdown);
    let transformers = transformers.filter(|one| has_italic || !one.is_italic());
    loaded.markdown = Markdown::new(transformers.cloned(), loaded.nodes.keys().cloned());
    Ok(loaded)
}
