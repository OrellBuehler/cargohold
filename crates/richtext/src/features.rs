use std::{collections::HashMap, sync::Arc};

use cargohold_contracts::{
    BlockRef, Document, Error, Field, FieldKind, PrepareEditor, Result, SanitizedCollection,
    SanitizedConfig, Value, blocks, document, json, number,
};
use indexmap::IndexMap;

use crate::{
    feature::{Check, Feature, Node, NodeFields, RelatedTo},
    filter::apply_base_filter,
    link::link_feature,
    markdown::{ListKind, Transformer},
    panel::SubFields,
};

pub(crate) const HEADINGS: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];

pub(crate) fn built_in(key: &str, client: &str) -> Feature {
    Feature::new(key).client(format!(
        "@payloadcms/richtext-lexical/client#{client}Client"
    ))
}

macro_rules! plain_features {
    ($($name:ident $key:literal $client:literal;)+) => {
        $(pub fn $name() -> Feature {
            built_in($key, $client)
        })+
    };
}

plain_features! {
    align_feature "align" "AlignFeature";
    debug_jsx_converter_feature "jsxConverter" "DebugJsxConverterFeature";
    inline_toolbar_feature "toolbarInline" "InlineToolbarFeature";
    paragraph_feature "paragraph" "ParagraphFeature";
    subscript_feature "subscript" "SubscriptFeature";
    superscript_feature "superscript" "SuperscriptFeature";
    test_recorder_feature "testRecorder" "TestRecorderFeature";
    tree_view_feature "treeView" "TreeViewFeature";
    underline_feature "underline" "UnderlineFeature";
}

pub fn bold_feature() -> Feature {
    built_in("bold", "BoldFeature")
        .loads_after_if_present("italic")
        .markdown(Transformer::bold())
}

pub fn italic_feature() -> Feature {
    built_in("italic", "ItalicFeature").markdown(Transformer::italic())
}

pub fn strikethrough_feature() -> Feature {
    built_in("strikethrough", "StrikethroughFeature").markdown(Transformer::strikethrough())
}

pub fn inline_code_feature() -> Feature {
    built_in("inlineCode", "InlineCodeFeature").markdown(Transformer::inline_code())
}

pub fn blockquote_feature() -> Feature {
    built_in("blockquote", "BlockquoteFeature")
        .markdown([Transformer::Quote])
        .node(Node::new("quote"))
}

pub fn horizontal_rule_feature() -> Feature {
    built_in("horizontalRule", "HorizontalRuleFeature")
        .markdown([Transformer::Rule])
        .node(Node::new("horizontalrule"))
}

fn list_feature(
    key: &str,
    client: &str,
    kind: ListKind,
    unless: &'static [&'static str],
) -> Feature {
    built_in(key, client)
        .markdown([Transformer::List(kind)])
        .node(Node::new("list").check(Check::List).unless(unless))
        .node(Node::new("listitem").check(Check::ListItem).unless(unless))
}

pub fn unordered_list_feature() -> Feature {
    list_feature(
        "unorderedList",
        "UnorderedListFeature",
        ListKind::Bullet,
        &[],
    )
}

pub fn ordered_list_feature() -> Feature {
    list_feature(
        "orderedList",
        "OrderedListFeature",
        ListKind::Number,
        &["unorderedList"],
    )
}

pub fn checklist_feature() -> Feature {
    let others = &["unorderedList", "orderedList"];
    list_feature("checklist", "ChecklistFeature", ListKind::Check, others)
}

pub fn table_feature() -> Feature {
    built_in("table", "TableFeature")
        .markdown([Transformer::Table])
        .node(Node::new("table"))
        .node(Node::new("tablecell").check(Check::TableCell))
        .node(Node::new("tablerow"))
        .finish_with(|feature, args| {
            let size = |name: &str| number(name).default_value(5).required();
            let fields = vec![size("rows").into(), size("columns").into()];
            let fields = (args.finish_fields)(fields)?;
            Ok(feature.sub_fields(SubFields::Named("fields".into(), fields)))
        })
}

macro_rules! options {
    ($($feature:ident $function:ident { $($field:ident: $ty:ty,)* })+) => {
        $(
            #[derive(Clone, Debug, Default)]
            pub struct $feature {
                $($field: Option<$ty>,)*
            }

            pub fn $function() -> $feature {
                $feature::default()
            }

            impl $feature {
                $(pub fn $field(mut self, $field: impl Into<$ty>) -> Self {
                    self.$field = Some($field.into());
                    self
                })*
            }
        )+
    };
}

pub(crate) use options;

#[derive(Clone, Debug, Default)]
pub struct Slugs(pub(crate) Vec<String>);

impl<S: Into<String>, const N: usize> From<[S; N]> for Slugs {
    fn from(slugs: [S; N]) -> Self {
        Self(slugs.map(Into::into).into())
    }
}

impl From<Vec<String>> for Slugs {
    fn from(slugs: Vec<String>) -> Self {
        Self(slugs)
    }
}

options! {
    HeadingFeature heading_feature {
        enabled_heading_sizes: Slugs,
    }
    IndentFeature indent_feature {
        disabled_nodes: Slugs,
        disable_tab_node: bool,
    }
    FixedToolbarFeature fixed_toolbar_feature {
        apply_to_focused_editor: bool,
        custom_groups: Value,
        disable_if_parent_has_fixed_toolbar: bool,
    }
    TextStateFeature text_state_feature {
        state: Value,
    }
    RelationshipFeature relationship_feature {
        disabled_collections: Slugs,
        enabled_collections: Slugs,
        max_depth: i64,
    }
}

impl From<HeadingFeature> for Feature {
    fn from(options: HeadingFeature) -> Self {
        let props = options.enabled_heading_sizes.clone().map(|sizes| {
            let mut sizes = sizes.0;
            sizes.sort();
            json!({ "enabledHeadingSizes": sizes })
        });
        let mut sizes = options
            .enabled_heading_sizes
            .unwrap_or_else(|| HEADINGS.into())
            .0;
        sizes.sort();
        built_in("heading", "HeadingFeature")
            .markdown([Transformer::heading(&sizes)])
            .client_props(props.unwrap_or_else(|| json!({})))
            .node(Node::new("heading").check(Check::Heading(sizes)))
    }
}

impl From<IndentFeature> for Feature {
    fn from(options: IndentFeature) -> Self {
        let mut props = Document::new();
        if let Some(Slugs(nodes)) = options.disabled_nodes {
            props.insert("disabledNodes".into(), json!(nodes));
        }
        if let Some(is_disabled) = options.disable_tab_node {
            props.insert("disableTabNode".into(), is_disabled.into());
        }
        built_in("indent", "IndentFeature").client_props(props)
    }
}

impl From<FixedToolbarFeature> for Feature {
    fn from(options: FixedToolbarFeature) -> Self {
        let mut props = document! {
            "applyToFocusedEditor": options.apply_to_focused_editor.unwrap_or(false),
            "disableIfParentHasFixedToolbar":
                options.disable_if_parent_has_fixed_toolbar.unwrap_or(false),
        };
        if let Some(groups) = options.custom_groups {
            props.insert("customGroups".into(), groups);
        }
        built_in("toolbarFixed", "FixedToolbarFeature").client_props(props)
    }
}

impl From<TextStateFeature> for Feature {
    fn from(options: TextStateFeature) -> Self {
        let mut props = Document::new();
        if let Some(state) = options.state {
            props.insert("state".into(), state);
        }
        built_in("textState", "TextStateFeature").client_props(props)
    }
}

fn enabled_slugs(
    config: &SanitizedConfig,
    enabled: Option<&Slugs>,
    disabled: Option<&Slugs>,
    is_upload: bool,
) -> Vec<String> {
    let has = |list: Option<&Slugs>, slug: &String| {
        list.filter(|list| !list.0.is_empty())
            .map(|list| list.0.contains(slug))
    };
    let is_enabled = |collection: &SanitizedCollection| {
        collection.admin.enable_rich_text_relationship
            && collection.upload.is_enabled() == is_upload
            && has(enabled, &collection.slug).unwrap_or(true)
            && !has(disabled, &collection.slug).unwrap_or(false)
    };
    let collections = config.collections.iter().filter(|one| is_enabled(one));
    collections.map(|one| one.slug.clone()).collect()
}

fn slug_filter(enabled: Option<&Slugs>, disabled: Option<&Slugs>) -> Document {
    let lists = [
        ("disabledCollections", disabled),
        ("enabledCollections", enabled),
    ];
    let mut filter = Document::new();
    for (name, slugs) in lists {
        if let Some(Slugs(slugs)) = slugs.filter(|slugs| !slugs.0.is_empty()) {
            let mut slugs = slugs.clone();
            slugs.sort();
            filter.insert(name.into(), slugs.into());
        }
    }
    filter
}

impl From<RelationshipFeature> for Feature {
    fn from(options: RelationshipFeature) -> Self {
        built_in("relationship", "RelationshipFeature").finish_with(move |feature, args| {
            let slugs = enabled_slugs(
                args.config,
                options.enabled_collections.as_ref(),
                options.disabled_collections.as_ref(),
                false,
            );
            let mut node = Node::new("relationship").check(Check::Relation);
            node.relation = Some(RelatedTo {
                slugs: slugs.clone(),
                filter: slug_filter(
                    options.enabled_collections.as_ref(),
                    options.disabled_collections.as_ref(),
                ),
                max_depth: options.max_depth,
            });
            Ok(feature
                .client_props(json!({ "enabledCollectionSlugs": slugs }))
                .node(node))
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct UploadFeature {
    collections: IndexMap<String, Vec<Field>>,
    disabled_collections: Option<Slugs>,
    enabled_collections: Option<Slugs>,
    max_depth: Option<i64>,
}

pub fn upload_feature() -> UploadFeature {
    UploadFeature::default()
}

impl UploadFeature {
    pub fn collection(
        mut self,
        slug: impl Into<String>,
        fields: impl IntoIterator<Item = Field>,
    ) -> Self {
        self.collections
            .insert(slug.into(), fields.into_iter().collect());
        self
    }

    pub fn disabled_collections(mut self, slugs: impl Into<Slugs>) -> Self {
        self.disabled_collections = Some(slugs.into());
        self
    }

    pub fn enabled_collections(mut self, slugs: impl Into<Slugs>) -> Self {
        self.enabled_collections = Some(slugs.into());
        self
    }

    pub fn max_depth(mut self, max_depth: i64) -> Self {
        self.max_depth = Some(max_depth);
        self
    }
}

impl From<UploadFeature> for Feature {
    fn from(options: UploadFeature) -> Self {
        built_in("upload", "UploadFeature")
            .markdown([Transformer::Upload])
            .finish_with(move |mut feature, args| {
                let slugs = enabled_slugs(
                    args.config,
                    options.enabled_collections.as_ref(),
                    options.disabled_collections.as_ref(),
                    true,
                );
                let mut own = HashMap::new();
                let mut client = Document::new();
                for (slug, fields) in &options.collections {
                    let has_fields = !fields.is_empty();
                    client.insert(slug.clone(), json!({ "hasExtraFields": has_fields }));
                    if has_fields {
                        let fields = (args.finish_fields)(fields.clone())?;
                        let named = SubFields::Named(slug.clone(), fields.clone());
                        feature = feature.sub_fields(named);
                        own.insert(slug.clone(), fields);
                    }
                }
                let all = NodeFields::ByRelation(Arc::new(own.clone()));
                own.retain(|slug, _| slugs.contains(slug));
                let mut node = Node::new("upload").check(Check::Upload(all));
                node.fields = Some(NodeFields::ByRelation(Arc::new(own)));
                node.relation = Some(RelatedTo {
                    slugs: slugs.clone(),
                    filter: slug_filter(
                        options.enabled_collections.as_ref(),
                        options.disabled_collections.as_ref(),
                    ),
                    max_depth: options.max_depth,
                });
                Ok(feature
                    .has_sub_fields()
                    .client_props(json!({ "collections": client, "enabledCollectionSlugs": slugs }))
                    .node(node))
            })
    }
}

#[derive(Clone, Debug, Default)]
pub struct BlocksFeature {
    blocks: Vec<BlockRef>,
    inline_blocks: Vec<BlockRef>,
}

pub fn blocks_feature() -> BlocksFeature {
    BlocksFeature::default()
}

impl BlocksFeature {
    pub fn block(mut self, block: impl Into<BlockRef>) -> Self {
        self.blocks.push(block.into());
        self
    }

    pub fn inline_block(mut self, block: impl Into<BlockRef>) -> Self {
        self.inline_blocks.push(block.into());
        self
    }
}

fn finished_blocks(
    name: &str,
    list: &[BlockRef],
    args: &PrepareEditor<'_>,
) -> Result<Vec<BlockRef>> {
    let field = blocks(name).blocks(list.to_vec()).into();
    let mut fields = (args.finish_fields)(vec![field])?;
    let Some(FieldKind::Blocks(kind)) = fields.first_mut().map(|field| &mut field.kind) else {
        return Ok(Vec::new());
    };
    let mut finished = std::mem::take(&mut kind.blocks);
    for block in &mut finished {
        match block {
            BlockRef::Slug(slug) if args.config.block(slug).is_none() => {
                return Err(Error::configuration(
                    "Error",
                    format!("Block not found for slug: {slug}"),
                ));
            }
            BlockRef::Slug(_) => {}
            BlockRef::Block(block) => apply_base_filter(&mut block.fields),
        }
    }
    Ok(finished)
}

impl From<BlocksFeature> for Feature {
    fn from(options: BlocksFeature) -> Self {
        let own = built_in("blocks", "BlocksFeature").has_sub_fields();
        own.finish_with(move |mut feature, args| {
            let lists = [
                ("block", "lexical_blocks", &options.blocks),
                (
                    "inlineBlock",
                    "lexical_inline_blocks",
                    &options.inline_blocks,
                ),
            ];
            for (kind, name, list) in lists {
                let list = finished_blocks(name, list, args)?;
                for block in &list {
                    let block = match block {
                        BlockRef::Slug(slug) => args.config.block(slug).map(|own| &own.block),
                        BlockRef::Block(block) => Some(&**block),
                    };
                    let is_inline = kind == "inlineBlock";
                    let transformer = block.map(|block| Transformer::block(block, is_inline));
                    feature.markdown.extend(transformer.transpose()?.flatten());
                }
                for block in &list {
                    feature = feature.sub_fields(SubFields::Block {
                        list: name,
                        block: block.clone(),
                    });
                }
                let fields = NodeFields::Blocks(list.into());
                let mut node = Node::new(kind).check(Check::Block(fields.clone()));
                node.fields = Some(fields);
                feature = feature.node(node);
            }
            Ok(feature)
        })
    }
}

pub fn default_features() -> Vec<Feature> {
    vec![
        bold_feature(),
        italic_feature(),
        underline_feature(),
        strikethrough_feature(),
        subscript_feature(),
        superscript_feature(),
        inline_code_feature(),
        paragraph_feature(),
        heading_feature().into(),
        align_feature(),
        indent_feature().into(),
        unordered_list_feature(),
        ordered_list_feature(),
        checklist_feature(),
        link_feature().into(),
        relationship_feature().into(),
        blockquote_feature(),
        upload_feature().into(),
        horizontal_rule_feature(),
        inline_toolbar_feature(),
    ]
}

pub(crate) fn instruction_features() -> Vec<Feature> {
    vec![
        paragraph_feature(),
        heading_feature()
            .enabled_heading_sizes(["h2", "h3", "h4"])
            .into(),
        bold_feature(),
        italic_feature(),
        strikethrough_feature(),
        unordered_list_feature(),
        ordered_list_feature(),
        fixed_toolbar_feature().into(),
        inline_toolbar_feature(),
    ]
}
