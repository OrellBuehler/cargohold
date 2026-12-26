use cargohold_contracts::{
    BlockRef, Document, Field, Result, SchemaVariant, Value, flatten_fields,
};
use cargohold_fields::js::to_json_text;
use serde_json::json;

use super::{NodeSchemaArgs, format, hash, reference, types, version};
use crate::feature::{Check, Node, NodeFields};

const HEADINGS: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];
const LINK_FIELDS: [&str; 4] = ["doc", "linkType", "newTab", "url"];

type Args<'a, 'b> = &'a mut NodeSchemaArgs<'b>;

pub(super) fn built_in(args: Args) -> Vec<Value> {
    vec![text(args), tab(args), line_break(args), paragraph(args)]
}

fn text_format() -> Value {
    json!({
        "type": "integer",
        "description": "Active text formats as a bitmask, OR-ed together (0 = none): bold=1, italic=2, strikethrough=4, underline=8, code=16, subscript=32, superscript=64, highlight=128, lowercase=256, uppercase=512. e.g. bold + italic = 3.",
    })
}

fn text_mode() -> Value {
    json!({
        "type": "string",
        "enum": ["normal", "token", "segmented"],
        "tsType": "LexicalTextMode",
    })
}

fn text(args: Args) -> Value {
    args.schemas.add_types(types::TEXT_MODE);
    args.schemas.add_types(types::TEXT);
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "type": { "type": "string", "const": "text" },
            "detail": { "type": "integer" },
            "format": text_format(),
            "mode": text_mode(),
            "style": { "type": "string" },
            "text": { "type": "string" },
            "version": version(),
        },
        "required": ["detail", "format", "mode", "style", "text", "type"],
        "tsType": "SerializedTextNode",
    })
}

fn tab(args: Args) -> Value {
    args.schemas.add_types(types::TEXT_MODE);
    args.schemas.add_types(types::TAB);
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "type": { "type": "string", "const": "tab" },
            "detail": {
                "const": 2,
                "description": "Always 2 (Lexical IS_UNMERGEABLE); other values throw.",
            },
            "format": text_format(),
            "mode": text_mode(),
            "style": { "type": "string" },
            "text": { "const": "\t", "description": "Always a single tab character." },
            "version": version(),
        },
        "required": ["detail", "format", "mode", "style", "text", "type"],
        "tsType": "SerializedTabNode",
    })
}

fn plain(kind: &str, ts_type: &str) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "type": { "type": "string", "const": kind },
            "version": version(),
        },
        "required": ["type"],
        "tsType": ts_type,
    })
}

fn line_break(args: Args) -> Value {
    args.schemas.add_types(types::LINE_BREAK);
    plain("linebreak", "SerializedLineBreakNode")
}

fn paragraph(args: Args) -> Value {
    args.schemas.add_types(types::PARAGRAPH);
    let properties = [
        ("textFormat", json!({ "type": "integer" })),
        ("textStyle", json!({ "type": "string" })),
    ];
    let ts_type = format!("SerializedParagraphNode<{}>", args.node_union_name);
    let required = ["textFormat", "textStyle"];
    args.element("paragraph", properties, &required, Some(ts_type))
}

pub(super) fn root(args: Args) -> Value {
    args.schemas.add_types(types::ROOT);
    let is_required = args.field.base.required;
    let kind = if is_required {
        json!("object")
    } else {
        json!(["object", "null"])
    };
    let null = if is_required { "" } else { " | null" };
    json!({
        "type": kind,
        "additionalProperties": false,
        "properties": { "root": args.element("root", [], &[], None) },
        "required": ["root"],
        "tsType": format!("LexicalRichText<{}>{null}", args.node_union_name),
    })
}

pub(super) fn schema(node: &Node, args: Args) -> Result<Option<Value>> {
    if let Some(schema) = &node.schema {
        return schema.0(args).map(Some);
    }
    let blocks = match &node.fields {
        Some(NodeFields::Blocks(blocks)) => &**blocks,
        _ => &[],
    };
    Ok(Some(match &*node.kind {
        "heading" => heading(node, args),
        "quote" => {
            args.schemas.add_types(types::QUOTE);
            let ts_type = format!("SerializedQuoteNode<{}>", args.node_union_name);
            args.element("quote", [], &[], Some(ts_type))
        }
        "horizontalrule" => {
            args.schemas.add_types(types::HORIZONTAL_RULE);
            plain("horizontalrule", "SerializedHorizontalRuleNode")
        }
        "list" => list(args),
        "listitem" => list_item(args),
        "table" => table(args),
        "tablecell" => table_cell(args),
        "tablerow" => {
            args.schemas.add_types(types::TABLE);
            let ts_type = format!("SerializedTableRowNode<{}>", args.node_union_name);
            let height = [("height", json!({ "type": "integer" }))];
            args.element("tablerow", height, &[], Some(ts_type))
        }
        "relationship" => relationship(node, args),
        "upload" => upload(node, args)?,
        "link" | "autolink" => return link(node, args),
        "block" | "inlineBlock" if !blocks.is_empty() => block(&node.kind, blocks, args)?,
        _ => return Ok(None),
    }))
}

pub(super) fn hash_key(node: &Node, schema: &Value, variant: SchemaVariant) -> Option<Value> {
    if node.schema.is_some() || !matches!(&*node.kind, "relationship" | "upload") {
        return None;
    }
    let relation = node.relation.as_ref()?;
    let mut key = relation.filter.clone();
    if node.kind == "upload" {
        let one = std::slice::from_ref(schema);
        let all = schema.get("oneOf").and_then(Value::as_array);
        let extra = all.map_or(one, Vec::as_slice).iter().filter_map(|schema| {
            let properties = schema.get("properties")?;
            let fields = properties.get("fields")?.get("$ref")?;
            let slug = properties.get("relationTo")?.get("const")?;
            Some(json!([slug, fields]))
        });
        key.insert("extraFields".into(), extra.collect());
    }
    let is_input = variant == SchemaVariant::Input && !relation.slugs.is_empty();
    key.insert(
        "variant".into(),
        if is_input { "input" } else { "output" }.into(),
    );
    Some(json!({ "type": node.kind, "hashKey": key }))
}

fn heading(node: &Node, args: Args) -> Value {
    args.schemas.add_types(types::HEADING);
    let sizes = node.checks.iter().find_map(|check| match check {
        Check::Heading(sizes) => Some(sizes.as_slice()),
        _ => None,
    });
    let sizes = sizes.unwrap_or_default();
    let has_all =
        sizes.len() == HEADINGS.len() && sizes.iter().all(|own| HEADINGS.contains(&&**own));
    let union = args.node_union_name;
    let ts_type = if sizes.is_empty() || has_all {
        format!("SerializedHeadingNode<{union}>")
    } else {
        let sizes: Vec<_> = sizes.iter().map(|size| format!("'{size}'")).collect();
        format!("SerializedHeadingNode<{union}, {}>", sizes.join(" | "))
    };
    let tag = if sizes.is_empty() {
        json!({ "type": "string" })
    } else {
        json!({ "type": "string", "enum": sizes })
    };
    args.element("heading", [("tag", tag)], &["tag"], Some(ts_type))
}

fn list(args: Args) -> Value {
    args.schemas.add_types(types::LIST);
    let properties = [
        ("checked", json!({ "type": "boolean" })),
        (
            "listType",
            json!({ "type": "string", "enum": ["number", "bullet", "check"] }),
        ),
        ("start", json!({ "type": "integer" })),
        ("tag", json!({ "type": "string", "enum": ["ul", "ol"] })),
    ];
    let ts_type = format!("SerializedListNode<{}>", args.node_union_name);
    args.element(
        "list",
        properties,
        &["listType", "start", "tag"],
        Some(ts_type),
    )
}

fn list_item(args: Args) -> Value {
    args.schemas.add_types(types::LIST_ITEM);
    let properties = [
        ("checked", json!({ "type": "boolean" })),
        ("value", json!({ "type": "integer" })),
    ];
    let ts_type = format!("SerializedListItemNode<{}>", args.node_union_name);
    args.element("listitem", properties, &["value"], Some(ts_type))
}

fn table(args: Args) -> Value {
    args.schemas.add_types(types::TABLE);
    let properties = [
        (
            "colWidths",
            json!({ "type": "array", "items": { "type": "number" } }),
        ),
        ("frozenColumnCount", json!({ "type": "integer" })),
        ("frozenRowCount", json!({ "type": "integer" })),
        ("rowStriping", json!({ "type": "boolean" })),
    ];
    let ts_type = format!("SerializedTableNode<{}>", args.node_union_name);
    args.element("table", properties, &[], Some(ts_type))
}

fn table_cell(args: Args) -> Value {
    args.schemas.add_types(types::TABLE);
    let properties = [
        (
            "backgroundColor",
            json!({ "oneOf": [{ "type": "string" }, { "type": "null" }] }),
        ),
        (
            "colSpan",
            json!({ "type": "integer", "description": "How many columns this cell spans (default 1)." }),
        ),
        (
            "headerState",
            json!({
                "type": "integer",
                "description": "Header bitmask: 0 = normal cell, 1 = row header, 2 = column header, 3 = both.",
            }),
        ),
        (
            "rowSpan",
            json!({ "type": "integer", "description": "How many rows this cell spans (default 1)." }),
        ),
        ("verticalAlign", json!({ "type": "string" })),
        ("width", json!({ "type": "integer" })),
    ];
    let ts_type = format!("SerializedTableCellNode<{}>", args.node_union_name);
    args.element("tablecell", properties, &["headerState"], Some(ts_type))
}

fn document(args: &NodeSchemaArgs, slug: &str, input: &str, output: &str) -> Value {
    let id = args.schemas.id_type(slug);
    if args.schemas.variant() == SchemaVariant::Input {
        return json!({ "type": id, "description": input });
    }
    json!({ "description": output, "oneOf": [{ "type": id }, { "$ref": reference(slug) }] })
}

fn one_of(kind: &str, mut variants: Vec<Value>, ts_type: String) -> Value {
    let mut schema = match variants.len() {
        0 => {
            return json!({
                "type": "object",
                "additionalProperties": true,
                "properties": {
                    "type": { "type": "string", "const": kind },
                    "version": version(),
                },
                "required": ["type"],
            });
        }
        1 => variants.remove(0),
        _ => json!({ "oneOf": variants }),
    };
    schema["tsType"] = ts_type.into();
    schema
}

fn slugs(node: &Node) -> &[String] {
    let relation = node.relation.as_ref();
    relation.map_or(&[], |relation| relation.slugs.as_slice())
}

fn relationship(node: &Node, args: Args) -> Value {
    let (source, name) = match args.schemas.variant() {
        SchemaVariant::Input => (types::RELATIONSHIP_INPUT, "SerializedRelationshipNodeInput"),
        SchemaVariant::Output => (types::RELATIONSHIP, "SerializedRelationshipNode"),
    };
    args.schemas.add_types(source);
    let variants = slugs(node).iter().map(|slug| {
        let value = document(
            args,
            slug,
            "The related document ID.",
            "The related document by ID (string or number). Populated to the full document when read at depth > 0.",
        );
        json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "type": { "type": "string", "const": "relationship" },
                "format": format(),
                "relationTo": { "type": "string", "const": slug },
                "value": value,
                "version": version(),
            },
            "required": ["format", "relationTo", "type", "value"],
        })
    });
    let variants = variants.collect();
    let slugs: Vec<_> = slugs(node).iter().map(|slug| format!("'{slug}'")).collect();
    let ts_type = format!("{name}<{}>", slugs.join(" | "));
    one_of("relationship", variants, ts_type)
}

fn fields_of(fields: &[Field], args: Args) -> Result<(Document, Vec<Value>)> {
    let fields = flatten_fields(fields);
    if fields.is_empty() {
        return Ok(Default::default());
    }
    let mut schema = args.schemas.fields(&fields)?;
    let properties = match schema.shift_remove("properties") {
        Some(Value::Object(properties)) => properties,
        _ => Document::new(),
    };
    let required = match schema.shift_remove("required") {
        Some(Value::Array(required)) => required,
        _ => Vec::new(),
    };
    Ok((properties, required))
}

fn upload(node: &Node, args: Args) -> Result<Value> {
    let (source, name) = match args.schemas.variant() {
        SchemaVariant::Input => (types::UPLOAD_INPUT, "SerializedUploadNodeInput"),
        SchemaVariant::Output => (types::UPLOAD, "SerializedUploadNode"),
    };
    args.schemas.add_types(source);
    let mut ts_types = Vec::new();
    let mut variants = Vec::new();
    for slug in slugs(node) {
        let own = match &node.fields {
            Some(NodeFields::ByRelation(fields)) => fields.get(slug),
            _ => None,
        };
        let own = own.map(Vec::as_slice).unwrap_or_default();
        let has_fields = !flatten_fields(own).is_empty();
        let (properties, required) = fields_of(own, args)?;
        let mut fields = json!({
            "type": "object",
            "additionalProperties": false,
            "properties": properties,
            "required": required,
        });
        if has_fields {
            let fields_name = format!("LexicalUploadFields_{}", hash(&to_json_text(&fields)));
            ts_types.push(format!("{name}<'{slug}', {fields_name}>"));
            let link = json!({ "$ref": reference(&fields_name) });
            let schema = std::mem::replace(&mut fields, link);
            args.schemas.definitions().insert(fields_name, schema);
        } else {
            ts_types.push(format!("{name}<'{slug}'>"));
        }
        let value = document(
            args,
            slug,
            "The uploaded file ID.",
            "The uploaded file by ID (string or number). Populated to the full upload document when read at depth > 0.",
        );
        variants.push(json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "id": { "type": "string" },
                "type": { "type": "string", "const": "upload" },
                "fields": fields,
                "format": format(),
                "relationTo": { "type": "string", "const": slug },
                "value": value,
                "version": version(),
            },
            "required": ["fields", "format", "id", "relationTo", "type", "value"],
        }));
    }
    Ok(one_of("upload", variants, ts_types.join(" | ")))
}

fn link(node: &Node, args: Args) -> Result<Option<Value>> {
    let fields = node.checks.iter().find_map(|check| match check {
        Check::Fields(NodeFields::Same(fields)) => Some(&**fields),
        _ => None,
    });
    let Some(own) = fields else {
        return Ok(None);
    };
    args.schemas.add_types(types::LINK);
    let (mut properties, own_required) = fields_of(own, args)?;
    let value = json!({
        "oneOf": [
            { "type": "string" },
            { "type": "number" },
            {
                "type": "object",
                "additionalProperties": true,
                "properties": { "id": { "type": ["string", "number"] } },
                "required": ["id"],
            },
        ],
    });
    let doc = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "frontendURL": { "type": ["string", "null"] },
            "relationTo": { "type": "string" },
            "value": value,
        },
        "required": ["relationTo", "value"],
    });
    let standard = [
        ("doc", json!({ "oneOf": [doc, { "type": "null" }] })),
        (
            "linkType",
            json!({ "type": "string", "enum": ["custom", "internal"] }),
        ),
        ("newTab", json!({ "type": "boolean" })),
        ("url", json!({ "type": "string" })),
    ];
    properties.extend(standard.map(|(key, schema)| (key.into(), schema)));
    let mut required = vec![json!("linkType"), json!("newTab")];
    for name in own_required {
        if !required.contains(&name) {
            required.push(name);
        }
    }
    let mut schema = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": properties,
        "required": required,
    });
    let mut fields_name = "LexicalLinkFields".to_string();
    let names = own.iter().filter_map(Field::name);
    if names.into_iter().any(|name| !LINK_FIELDS.contains(&name)) {
        fields_name = format!("LexicalLinkFields_{}", hash(&to_json_text(&schema)));
        let link = json!({ "$ref": reference(&fields_name) });
        let schema = std::mem::replace(&mut schema, link);
        let definitions = args.schemas.definitions();
        definitions.insert(fields_name.clone(), schema);
    }
    let union = args.node_union_name;
    let mut properties = vec![("fields", schema)];
    let name = if node.kind == "link" {
        properties.insert(0, ("id", json!({ "type": "string" })));
        "SerializedLinkNode"
    } else {
        "SerializedAutoLinkNode"
    };
    let ts_type = format!("{name}<{union}, {fields_name}>");
    let schema = args.element(&node.kind, properties, &["fields"], Some(ts_type));
    Ok(Some(schema))
}

fn block(kind: &str, blocks: &[BlockRef], args: Args) -> Result<Value> {
    args.schemas.add_types(types::BLOCK);
    let is_inline = kind == "inlineBlock";
    let mut names = Vec::new();
    for block in blocks {
        let block = match block {
            BlockRef::Block(block) => (**block).clone(),
            BlockRef::Slug(slug) => match args.schemas.config().block(slug) {
                Some(block) => block.block.clone(),
                None => continue,
            },
        };
        let (own, own_required) = fields_of(&block.fields, args)?;
        let is_own = |name: &str| !matches!(name, "id" | "blockName");
        let mut properties = json!({
            "id": { "type": "string" },
            "blockType": { "type": "string", "const": block.slug },
        });
        if let Some(properties) = properties.as_object_mut() {
            properties.extend(own.into_iter().filter(|(name, _)| is_own(name)));
            if !is_inline {
                let name = json!({ "type": ["string", "null"] });
                properties.insert("blockName".into(), name);
            }
        }
        let mut required = vec![json!("id"), json!("blockType")];
        let own_required = own_required.into_iter();
        required.extend(own_required.filter(|name| name.as_str().is_none_or(is_own)));
        let schema = json!({
            "type": "object",
            "additionalProperties": false,
            "properties": properties,
            "required": required,
        });
        names.push(args.schemas.name_block(&block, schema)?);
    }
    let mut links: Vec<_> = names
        .iter()
        .map(|name| json!({ "$ref": reference(name) }))
        .collect();
    let fields = if links.len() == 1 {
        links.remove(0)
    } else {
        json!({ "oneOf": links })
    };
    let name = if is_inline {
        "SerializedInlineBlockNode"
    } else {
        "SerializedBlockNode"
    };
    let mut properties = json!({
        "type": { "type": "string", "const": kind },
        "fields": fields,
    });
    let mut required = vec!["fields", "type"];
    if !is_inline {
        properties["format"] = format();
        required.insert(1, "format");
    }
    properties["version"] = version();
    Ok(json!({
        "type": "object",
        "additionalProperties": false,
        "properties": properties,
        "required": required,
        "tsType": format!("{name}<{}>", names.join(" | ")),
    }))
}
