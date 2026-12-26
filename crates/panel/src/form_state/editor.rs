use cargohold_contracts::{
    AllOr, BoxFuture, Component, Document, Editor, EditorAdmin, Field, Node, Req, Result, Value,
};

use super::{Build, Walk};
use crate::{
    component::{self, Props},
    schema::feature_path,
};

fn admin(req: &Req, admin: &EditorAdmin) -> Document {
    let flags = [
        ("hideAddBlockButton", admin.hide_add_block_button),
        (
            "hideDraggableBlockElement",
            admin.hide_draggable_block_element,
        ),
        ("hideGutter", admin.hide_gutter),
        (
            "hideInsertParagraphAtEnd",
            admin.hide_insert_paragraph_at_end,
        ),
    ];
    let flags = flags.into_iter().filter(|(_, is_set)| *is_set);
    let placeholder = admin.placeholder.as_ref();
    let placeholder = placeholder.and_then(|text| text.resolve(&req.i18n));
    let placeholder = placeholder.map(|text| ("placeholder".into(), text.into()));
    flags
        .map(|(name, is_set)| (name.into(), is_set.into()))
        .chain(placeholder)
        .collect()
}

struct Nodes<'a> {
    schema: &'a str,
    sub_fields: Vec<(String, Vec<Field>)>,
    collapsed: Option<&'a Value>,
    read_only: bool,
}

impl Walk<'_> {
    pub(super) fn editor_props(&self, editor: &Editor, schema: &str) -> Props {
        let req = self.build.req;
        let panel = editor.panel().unwrap_or_default();
        let sub_fields = editor.sub_fields(&req.cms.config);
        let mut features = Vec::new();
        let mut imports = Vec::new();
        let mut schemas = Vec::new();
        for (order, feature) in panel.features.into_iter().enumerate() {
            let mut sent = Vec::new();
            if let Some(provider) = feature.client.as_ref().and_then(component::name) {
                let mut props = feature.client_props;
                props.insert("featureKey".into(), feature.key.as_str().into());
                props.insert("order".into(), order.into());
                if let Some(Component::WithProps(config)) = feature.client
                    && let Some(client_props) = config.client_props
                {
                    props.insert("clientProps".into(), client_props.into());
                }
                sent.push(("clientFeatureProps", Node::from(props)));
                sent.push(("clientFeatureProvider", Node::reference(&provider)));
            }
            features.push((feature.key.clone(), Node::object(sent)));
            for (name, import) in &feature.imports {
                if let Some(import) = component::name(import) {
                    imports.push((format!("{}.{name}", feature.key), Node::reference(&import)));
                }
            }
            if let Some(names) = feature.schemas {
                let fields = sub_fields.iter().filter(|(name, _)| names.contains(name));
                let fields = fields.map(|(name, fields)| {
                    let fields = fields.iter().map(|field| self.client.field(field, &[]));
                    (feature_path(schema, name), Node::config(fields.collect()))
                });
                schemas.push((feature.key, Node::object(fields)));
            }
        }
        let mut props = component::props([
            ("clientFeatures", Node::object(features)),
            ("featureClientSchemaMap", Node::object(schemas)),
            (
                "lexicalEditorConfig",
                panel.config.unwrap_or_default().into(),
            ),
        ]);
        if !imports.is_empty() {
            props.insert("featureClientImportMap".into(), Node::object(imports));
        }
        let admin = admin(req, &panel.admin);
        if !admin.is_empty() {
            props.insert("admin".into(), admin.into());
        }
        if let Some(views) = panel.views.as_ref().and_then(component::name) {
            props.insert("views".into(), Node::reference(&views));
        }
        props
    }

    pub(super) async fn editor_state(
        &self,
        editor: &Editor,
        name: &str,
        schema: &str,
        value: Option<&Value>,
        read_only: bool,
    ) -> Result<Props> {
        let mut state = Props::new();
        let nodes = value.and_then(|value| value.get("root")?.get("children")?.as_array());
        if let Some(nodes) = nodes {
            let context = Nodes {
                schema,
                sub_fields: editor.sub_fields(&self.build.req.cms.config),
                collapsed: self.saved(name).and_then(|saved| saved.get("collapsed")),
                read_only,
            };
            self.nodes(&context, nodes, &mut state).await?;
        }
        Ok(state)
    }

    fn nodes<'b>(
        &'b self,
        context: &'b Nodes<'_>,
        nodes: &'b [Value],
        state: &'b mut Props,
    ) -> BoxFuture<'b, Result<()>> {
        Box::pin(async move {
            for node in nodes {
                if let Some(Value::Array(children)) = node.get("children") {
                    self.nodes(context, children, state).await?;
                }
                let kind = match node.get("type").and_then(Value::as_str) {
                    Some("block") => "lexical_blocks",
                    Some("inlineBlock") => "lexical_inline_blocks",
                    _ => continue,
                };
                let Some(Value::Object(data)) = node.get("fields") else {
                    continue;
                };
                let Some(id) = data.get("id").and_then(Value::as_str) else {
                    continue;
                };
                let slug = data.get("blockType").and_then(Value::as_str);
                let name = format!("blocks.{kind}.{}.fields", slug.unwrap_or("undefined"));
                let fields = context.sub_fields.iter().find(|(own, _)| *own == name);
                let fields = fields.map(|(_, fields)| fields.as_slice());
                let schema = feature_path(context.schema, &name);
                let build = Build {
                    entity: self.build.entity.clone(),
                    id: self.build.id.clone(),
                    operation: self.build.operation,
                    document: Some(Document::clone(&self.full)),
                    block: Some(data.clone()),
                    permissions: Some(AllOr::All),
                    preferences: Document::clone(&self.preferences),
                    read_only: context.read_only,
                    render_all: true,
                    ..Build::new(self.build.req, schema.as_str())
                };
                let form_state = build.run(fields.unwrap_or_default(), data.clone()).await?;
                let mut entry = vec![
                    ("formState", Node::object(form_state)),
                    ("schemaPath", schema.into()),
                ];
                let collapsed = context.collapsed.and_then(Value::as_array);
                if kind == "lexical_blocks" && collapsed.into_iter().flatten().any(|own| own == id)
                {
                    entry.push(("collapsed", true.into()));
                }
                state.insert(id.into(), Node::object(entry));
            }
            Ok(())
        })
    }
}
