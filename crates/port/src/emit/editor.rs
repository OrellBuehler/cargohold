use serde_json::Value;

use super::{Emitter, Entity, Kind, Scope};
use crate::{
    graph::{Item, Node, NodeKind},
    rust::quote,
    shapes::{LEXICAL, Shape, lexical_feature},
};

const DEFAULT_FEATURES: &[&str] = &[
    "bold",
    "italic",
    "underline",
    "strikethrough",
    "subscript",
    "superscript",
    "inlineCode",
    "paragraph",
    "heading",
    "align",
    "indent",
    "unorderedList",
    "orderedList",
    "checklist",
    "link",
    "relationship",
    "blockquote",
    "upload",
    "horizontalRule",
    "toolbarInline",
];

const DEFAULT_LINK_FIELDS: &[&str] = &["text", "linkType", "url", "doc", "newTab"];

struct Given {
    names: &'static [&'static str],
    list: &'static str,
    item: &'static str,
    has_name: fn(&str) -> String,
}

static FEATURES: Given = Given {
    names: DEFAULT_FEATURES,
    list: "features",
    item: "feature",
    has_name: |name| format!("feature.key() == {}", quote(name)),
};

static LINK_FIELDS: Given = Given {
    names: DEFAULT_LINK_FIELDS,
    list: "fields",
    item: "field",
    has_name: |name| format!("field.name() == Some({})", quote(name)),
};

enum Part {
    Default(Vec<String>),
    Own(Vec<String>),
    Root,
}

impl Given {
    fn condition(&self, names: &[String]) -> Option<String> {
        let has = |name: &&&str| names.iter().any(|own| own == *name);
        let kept: Vec<&str> = self.names.iter().filter(has).copied().collect();
        if kept != names {
            return None;
        }
        let missing: Vec<&str> = self
            .names
            .iter()
            .filter(|name| !has(name))
            .copied()
            .collect();
        let any = |names: &[&str]| {
            let checks: Vec<String> = names.iter().map(|name| (self.has_name)(name)).collect();
            checks.join(" || ")
        };
        Some(match missing.as_slice() {
            [] => String::new(),
            [name] => (self.has_name)(name).replacen("==", "!=", 1),
            _ if missing.len() <= kept.len() => format!("!({})", any(&missing)),
            _ => any(&kept),
        })
    }

    fn choice(&self, parts: &[Part]) -> Option<String> {
        let Self { list, item, .. } = self;
        if let [Part::Own(own)] = parts {
            return Some(format!("|_| vec![{}]", own.join(", ")));
        }
        let mut lines = Vec::new();
        for (number, part) in parts.iter().enumerate() {
            let is_first = number == 0;
            match part {
                Part::Root if is_first => {
                    lines.push(format!("let mut {list} = args.root_{list};"));
                }
                Part::Root => lines.push(format!("{list}.extend(args.root_{list});")),
                Part::Default(names) => {
                    let condition = self.condition(names)?;
                    if is_first {
                        lines.push(format!("let mut {list} = args.default_{list};"));
                        if !condition.is_empty() {
                            lines.push(format!("{list}.retain(|{item}| {condition});"));
                        }
                    } else {
                        let filter = match condition.is_empty() {
                            true => String::new(),
                            false => format!(".into_iter().filter(|{item}| {condition})"),
                        };
                        lines.push(format!("{list}.extend(args.default_{list}{filter});"));
                    }
                }
                Part::Own(own) if is_first => {
                    lines.push(format!("let mut {list} = vec![{}];", own.join(", ")));
                }
                Part::Own(own) => match own.as_slice() {
                    [one] => lines.push(format!("{list}.push({one});")),
                    _ => lines.push(format!("{list}.extend([{}]);", own.join(", "))),
                },
            }
        }
        Some(match lines.as_slice() {
            [] => "|_| Vec::new()".into(),
            [_] => format!(
                "|args| args.{}",
                lines[0].rsplit("args.").next()?.trim_end_matches(';')
            ),
            _ => format!("|args| {{\n{}\n{list}\n}}", lines.join("\n")),
        })
    }
}

impl<'e> Emitter<'e, '_> {
    pub(super) fn editor(
        &mut self,
        scope: &Scope,
        value: &'e Value,
        parent: &'e Value,
        name: &str,
    ) -> Option<String> {
        let (index, options, site) = match self.graph.item(value) {
            Item::Node(
                index,
                Node {
                    call: Some(call), ..
                },
            ) if self.callee(call.site).ends_with("lexicalEditor") => {
                (index, call.args.first(), call.site)
            }
            _ => {
                self.leave_value(scope, value, parent, name, "has no counterpart yet");
                return None;
            }
        };
        let Some(options) = options.filter(|options| self.graph.object(options).is_some()) else {
            return Some("lexical()".into());
        };
        if self.project.binding(site).is_some() || self.uses[index] > 1 {
            return self.named(scope, Entity::Editor, index, |this, scope| {
                this.lexical(scope, options)
            });
        }
        self.lexical(scope, options)
    }

    fn lexical(&mut self, scope: &Scope, options: &'e Value) -> Option<String> {
        let mut out = String::from("lexical()");
        if let Some(features) = self.graph.get(options, "features") {
            let items = self.chosen(features);
            match items.map(|items| (items, self.graph.array(features).is_some())) {
                Some((items, is_list)) => {
                    let parts = self.parts(items, |this, item| this.feature(scope, item, options));
                    match parts.as_slice() {
                        [] if is_list || items.is_empty() => out.push_str("\n.features([])"),
                        [Part::Own(own)] => {
                            for feature in own {
                                let feature = feature.strip_suffix(".into()").unwrap_or(feature);
                                out.push_str(&format!("\n.feature({feature})"));
                            }
                        }
                        [Part::Default(names)] if names == FEATURES.names => {}
                        _ => match FEATURES.choice(&parts) {
                            Some(choice) => out.push_str(&format!("\n.features_with({choice})")),
                            None => self.leave_value(
                                scope,
                                features,
                                options,
                                "editor.features",
                                "changes the order of the features",
                            ),
                        },
                    }
                }
                None if features.is_null() => {}
                None => self.leave_value(
                    scope,
                    features,
                    options,
                    "editor.features",
                    "could not be run without the app",
                ),
            }
        }
        self.setters(scope, LEXICAL, options, "editor", &["features"], &mut out);
        Some(out)
    }

    fn chosen(&self, value: &'e Value) -> Option<&'e [Value]> {
        match self.graph.item(value) {
            Item::Node(_, node) => self.graph.array(node.result.as_ref().unwrap_or(value)),
            _ => None,
        }
    }

    fn parts(
        &mut self,
        items: &'e [Value],
        mut own: impl FnMut(&mut Self, &'e Value) -> Option<String>,
    ) -> Vec<Part> {
        let mut parts: Vec<Part> = Vec::new();
        for item in items {
            let given = match self.graph.item(item) {
                Item::Node(
                    _,
                    Node {
                        kind: NodeKind::Other { name, text, .. },
                        ..
                    },
                ) => Some((name.as_str(), text.as_str())),
                Item::Node(_, Node { call: None, .. }) => self
                    .graph
                    .text(item, "key")
                    .filter(|key| {
                        let options = self.graph.get(item, "serverFeatureProps");
                        options.is_none_or(|options| {
                            matches!(self.graph.item(options), Item::Undefined)
                        }) && DEFAULT_FEATURES.contains(key)
                    })
                    .map(|key| ("DefaultFeature", key)),
                _ => None,
            };
            match given {
                Some(("RootFeature", _)) => parts.push(Part::Root),
                Some(("DefaultFeature" | "DefaultField", name)) => match parts.last_mut() {
                    Some(Part::Default(names)) => names.push(name.into()),
                    _ => parts.push(Part::Default(vec![name.into()])),
                },
                _ => {
                    if let Some(code) = own(self, item) {
                        match parts.last_mut() {
                            Some(Part::Own(own)) => own.push(code),
                            _ => parts.push(Part::Own(vec![code])),
                        }
                    }
                }
            }
        }
        parts
    }

    fn feature(&mut self, scope: &Scope, value: &'e Value, parent: &'e Value) -> Option<String> {
        let Some((key, shape)) = self
            .graph
            .text(value, "key")
            .and_then(|key| Some((key, lexical_feature(key)?)))
        else {
            let reason = "needs to be written by hand";
            self.leave_value(scope, value, parent, "editor.features", reason);
            return None;
        };
        let options = self.graph.get(value, "serverFeatureProps");
        let Some(options) = options.filter(|options| self.graph.object(options).is_some()) else {
            return Some(self.finished(shape, format!("{}()", shape.name)));
        };
        let path = format!("editor.{key}");
        let mut out = format!("{}()", shape.name);
        let special = match key {
            "blocks" => &["blocks", "inlineBlocks"][..],
            "link" => &["disableAutoLinks", "fields"],
            "upload" => &["collections"],
            _ => &[],
        };
        self.setters(scope, shape.props, options, &path, special, &mut out);
        for name in special {
            let Some(item) = self.graph.get(options, name).filter(|item| !item.is_null()) else {
                continue;
            };
            match *name {
                "blocks" | "inlineBlocks" => {
                    let setter = match *name {
                        "blocks" => "block",
                        _ => "inline_block",
                    };
                    for block in self.graph.array(item).unwrap_or_default() {
                        if let Some(block) = self.entity(scope, &Kind::Block, block) {
                            out.push_str(&format!("\n.{setter}({})", block.text));
                        }
                    }
                }
                "collections" => {
                    for (slug, collection) in self.graph.object(item).unwrap_or_default() {
                        let fields = match self.graph.get(collection, "fields") {
                            Some(fields) => self.list(scope, Entity::Fields, fields),
                            None => "[]".into(),
                        };
                        out.push_str(&format!("\n.collection({}, {fields})", quote(slug)));
                    }
                }
                "disableAutoLinks" => match item {
                    Value::Bool(true) => {
                        out.push_str("\n.disable_auto_links(DisableAutoLinks::Always)");
                    }
                    Value::String(_) => {
                        out.push_str("\n.disable_auto_links(DisableAutoLinks::CreationOnly)");
                    }
                    _ => {}
                },
                _ => {
                    let choice = self.chosen(item).and_then(|items| {
                        let parts = self.parts(items, |this, item| {
                            if this.is_changed(item) {
                                let what = format!("{path}.fields");
                                let reason = "changes a field that Payload adds";
                                this.leave_value(scope, item, options, &what, reason);
                                return None;
                            }
                            Some(this.entity(scope, &Kind::Field, item)?.into_exact())
                        });
                        LINK_FIELDS.choice(&parts)
                    });
                    match choice {
                        Some(choice) => out.push_str(&format!("\n.fields({choice})")),
                        None => self.leave_value(
                            scope,
                            item,
                            options,
                            &format!("{path}.fields"),
                            "could not be run without the app",
                        ),
                    }
                }
            }
        }
        Some(self.finished(shape, out))
    }

    fn is_changed(&self, value: &Value) -> bool {
        matches!(
            self.graph.item(value),
            Item::Node(_, Node { kind: NodeKind::Other { name, .. }, .. }) if name == "Changed"
        )
    }

    fn finished(&self, shape: &Shape, code: String) -> String {
        match shape.props.is_empty() {
            true => code,
            false => format!("{code}.into()"),
        }
    }
}
