use std::sync::Arc;

use cargohold_contracts::{
    ConditionArgs, Document, EntityConfig, Field, FieldAdmin, FieldHookArgs, FieldHookOutput,
    Hidden, Label, NodeHookArgs, NodeStage, Relation, Result, SanitizedCollection, SanitizedConfig,
    SelectOption, UrlArgs, ValidateArgs, Validity, Value, Where, checkbox, document, json, radio,
    relationship, text,
};

use crate::{
    feature::{Check, Feature, Node, NodeFields, OwnHook},
    features::{Slugs, built_in},
    filter::with_base_filter,
    markdown::Transformer,
    panel::SubFields,
    tree::each_node_mut,
    url::{encode_component, validate_url, validate_url_minimal},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisableAutoLinks {
    Always,
    CreationOnly,
}

pub struct LinkFieldsArgs<'a> {
    pub config: &'a SanitizedConfig,
    pub default_fields: Vec<Field>,
}

type LinkFields = dyn Fn(LinkFieldsArgs<'_>) -> Vec<Field> + Send + Sync;

#[derive(Clone, Default)]
pub struct LinkFeature {
    disable_auto_links: Option<DisableAutoLinks>,
    disabled_collections: Option<Slugs>,
    enabled_collections: Option<Slugs>,
    fields: Option<Arc<LinkFields>>,
    max_depth: Option<i64>,
}

pub fn link_feature() -> LinkFeature {
    LinkFeature::default()
}

impl LinkFeature {
    pub fn disable_auto_links(mut self, disable: DisableAutoLinks) -> Self {
        self.disable_auto_links = Some(disable);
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

    pub fn fields(
        mut self,
        fields: impl Fn(LinkFieldsArgs<'_>) -> Vec<Field> + Send + Sync + 'static,
    ) -> Self {
        self.fields = Some(Arc::new(fields));
        self
    }

    pub fn max_depth(mut self, max_depth: i64) -> Self {
        self.max_depth = Some(max_depth);
        self
    }

    fn enabled_relations(&self, config: &SanitizedConfig) -> Vec<String> {
        if let Some(Slugs(slugs)) = &self.enabled_collections {
            return slugs.clone();
        }
        let is_enabled = |collection: &SanitizedCollection| match &self.disabled_collections {
            Some(Slugs(slugs)) => !slugs.contains(&collection.slug),
            None => {
                let is_hidden = matches!(collection.admin.hidden, Some(Hidden::Always(true)));
                collection.admin.enable_rich_text_link && !is_hidden
            }
        };
        let collections = config.collections.iter().filter(|one| is_enabled(one));
        collections.map(|one| one.slug.clone()).collect()
    }

    fn default_fields(&self, config: &SanitizedConfig) -> Vec<Field> {
        let relations = self.enabled_relations(config);
        let has_relations = !relations.is_empty();
        let mut kinds = vec![option("custom", "fields:customURL")];
        if has_relations {
            kinds.push(option("internal", "fields:internalLink"));
        }
        let about = translated("fields:chooseBetweenCustomTextOrDocument");
        let mut url = text("url")
            .label(translated("fields:enterURL"))
            .required()
            .validate(check_url)
            .before_change(encode_url);
        if has_relations {
            url = url.admin(FieldAdmin::new().condition(|args| !is_internal(&args)));
        }
        let mut fields = vec![
            text("text")
                .label(translated("fields:textToDisplay"))
                .required()
                .into(),
            radio("linkType", kinds)
                .label(translated("fields:linkType"))
                .admin(FieldAdmin::new().description(about))
                .default_value("custom")
                .required()
                .into(),
            url.into(),
        ];
        if has_relations {
            let mut doc = relationship("doc", Relation::Many(relations))
                .label(translated("fields:chooseDocumentToLink"))
                .admin(FieldAdmin::new().condition(|args| is_internal(&args)))
                .required();
            doc.kind.max_depth = self.max_depth;
            let has_choice =
                self.enabled_collections.is_some() || self.disabled_collections.is_some();
            doc.kind.filter_options = Some(match has_choice {
                true => Where::default().into(),
                false => with_base_filter(None),
            });
            fields.push(doc.into());
        }
        fields.push(
            checkbox("newTab")
                .label(translated("fields:openInNewTab"))
                .into(),
        );
        fields
    }

    fn client_props(&self) -> Document {
        let mut props = Document::new();
        match self.disable_auto_links {
            Some(DisableAutoLinks::Always) => {
                props.insert("disableAutoLinks".into(), true.into());
            }
            Some(DisableAutoLinks::CreationOnly) => {
                props.insert("disableAutoLinks".into(), "creationOnly".into());
            }
            None => {}
        }
        let lists = [
            ("disabledCollections", &self.disabled_collections),
            ("enabledCollections", &self.enabled_collections),
        ];
        for (name, slugs) in lists {
            if let Some(Slugs(slugs)) = slugs {
                props.insert(name.into(), json!(slugs));
            }
        }
        props
    }
}

fn translated(key: &'static str) -> Label {
    Label::new(move |i18n| i18n.t(key))
}

fn option(value: &str, label: &'static str) -> SelectOption {
    SelectOption::Labeled {
        label: translated(label),
        value: value.into(),
    }
}

fn is_internal(args: &ConditionArgs) -> bool {
    args.sibling_data
        .get("linkType")
        .is_some_and(|kind| kind == "internal")
}

fn check_url(args: ValidateArgs) -> Validity {
    let kind = args.sibling_data.get("linkType");
    if kind.is_some_and(|kind| kind == "internal") {
        return Validity::Valid;
    }
    match args.value.as_ref().and_then(Value::as_str) {
        Some(url) if validate_url_minimal(url) => Validity::Valid,
        _ => "Invalid URL".into(),
    }
}

fn encode_url(args: FieldHookArgs) -> FieldHookOutput {
    match args.value.as_ref().and_then(Value::as_str) {
        Some(url) if !url.is_empty() && !validate_url(url) => {
            FieldHookOutput::value(encode_component(url))
        }
        _ => FieldHookOutput::default(),
    }
}

fn strip_frontend_urls(value: &mut Value) {
    each_node_mut(value, &mut |node| {
        if node.get("type").is_some_and(|kind| kind == "link")
            && let Some(Value::Object(fields)) = node.get_mut("fields")
            && let Some(Value::Object(doc)) = fields.get_mut("doc")
        {
            doc.shift_remove("frontendURL");
        }
    });
}

async fn attach_frontend_url(args: NodeHookArgs) -> Result<Option<Document>> {
    let NodeHookArgs {
        mut node,
        req,
        locale,
        ..
    } = args;
    let Some(Value::Object(fields)) = node.get_mut("fields") else {
        return Ok(None);
    };
    if fields.get("linkType").is_none_or(|kind| kind != "internal") {
        return Ok(None);
    }
    let Some(Value::Object(link)) = fields.get_mut("doc") else {
        return Ok(None);
    };
    let slug = link.get("relationTo").and_then(Value::as_str);
    let collection = slug.and_then(|slug| req.cms.config.collection(slug));
    let (Some(collection), Some(Value::Object(doc))) = (collection, link.get("value")) else {
        return Ok(None);
    };
    let Some(frontend_url) = &collection.frontend_url else {
        return Ok(None);
    };
    let url = frontend_url
        .call(UrlArgs {
            req: match locale {
                Some(locale) => req.with(|req| req.locale = Some(locale)),
                None => req.clone(),
            },
            data: Arc::new(doc.clone()),
            entity: EntityConfig::Collection(collection.clone()),
            frontend_url: None,
            token: None,
        })
        .await?;
    link.insert("frontendURL".into(), json!(url));
    Ok(Some(node))
}

fn default_text(fields: &[Field], name: &str, missing: &str) -> Option<Value> {
    use cargohold_contracts::DefaultValue::Value as Fixed;

    let field = fields.iter().rfind(|field| field.name() == Some(name))?;
    Some(match &field.default_value {
        Some(Fixed(Value::String(text))) => text.as_str().into(),
        _ => missing.into(),
    })
}

impl From<LinkFeature> for Feature {
    fn from(options: LinkFeature) -> Self {
        let mut own = built_in("link", "LinkFeature").markdown([Transformer::Link]);
        own.hooks
            .before_change
            .push(OwnHook::Change(strip_frontend_urls));
        own.finish_with(move |feature, args| {
            let default_fields = options.default_fields(args.config);
            let fields = match &options.fields {
                Some(change) => change(LinkFieldsArgs {
                    config: args.config,
                    default_fields,
                }),
                None => default_fields,
            };
            let fields = (args.finish_fields)(fields)?;
            let stored = fields.iter().filter(|field| field.name() != Some("text"));
            let stored = NodeFields::Same(stored.cloned().collect());
            let mut props = document! {};
            for (name, field, missing) in [
                ("defaultLinkType", "linkType", "custom"),
                ("defaultLinkURL", "url", "https://"),
            ] {
                if let Some(value) = default_text(&fields, field, missing) {
                    props.insert(name.into(), value);
                }
            }
            props.extend(options.client_props());
            let mut feature = feature
                .client_props(props)
                .sub_fields(SubFields::Named("fields".into(), fields));
            if options.disable_auto_links != Some(DisableAutoLinks::Always) {
                let check = Check::Fields(stored.clone());
                feature = feature.node(Node::new("autolink").check(check));
            }
            let mut link = Node::new("link")
                .check(Check::Fields(stored.clone()))
                .hook(NodeStage::AfterPopulate, attach_frontend_url);
            link.fields = Some(stored);
            Ok(feature.node(link))
        })
    }
}
