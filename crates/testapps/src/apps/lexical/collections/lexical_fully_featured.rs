use cargohold::{
    Block, BlockAdmin, Collection, Component, Document, FieldAdmin, FieldComponents, Labels,
    ReadHookArgs, Result, Value, array, code, document, json, relationship, rich_text,
    richtext::{
        blocks_feature, code_converter, fixed_toolbar_feature, lexical, table_feature,
        text_state_feature, tree_view_feature,
    },
    select, text,
};

fn return_null_items_for_block_state_regression(args: ReadHookArgs) -> Result<Option<Document>> {
    let mut doc = args.doc;
    let text = doc.get_mut("richText");
    if let Some(nodes) = text.and_then(|text| text.pointer_mut("/root/children")) {
        set_null_items(nodes);
    }
    Ok(Some(doc))
}

fn set_null_items(nodes: &mut Value) {
    const BLOCKS: [&str; 4] = [
        "regular-block",
        "empty-array-block",
        "localized-empty-array-block",
        "inline-block",
    ];
    for node in nodes.as_array_mut().into_iter().flatten() {
        let id = node["fields"]["id"].as_str();
        if id.is_some_and(|id| BLOCKS.contains(&id)) {
            node["fields"]["items"] = Value::Null;
        }
        if let Some(children) = node.get_mut("children") {
            set_null_items(children);
        }
    }
}

fn code_block() -> Block {
    Block::new("Code")
        .admin(
            BlockAdmin::new()
                .components([(
                    "Block".to_string(),
                    Component::with_props(
                        "@payloadcms/richtext-lexical/client#CodeBlockBlockComponent",
                        document! {},
                    ),
                )])
                .jsx("@payloadcms/richtext-lexical/client#codeConverterClient"),
        )
        .jsx(code_converter())
        .field(
            select(
                "language",
                [
                    ("abap", "ABAP"),
                    ("apex", "Apex"),
                    ("azcli", "Azure CLI"),
                    ("bat", "Batch"),
                    ("bicep", "Bicep"),
                    ("cameligo", "CameLIGO"),
                    ("clojure", "Clojure"),
                    ("coffee", "CoffeeScript"),
                    ("cpp", "C++"),
                    ("csharp", "C#"),
                    ("csp", "CSP"),
                    ("css", "CSS"),
                    ("cypher", "Cypher"),
                    ("dart", "Dart"),
                    ("dockerfile", "Dockerfile"),
                    ("ecl", "ECL"),
                    ("elixir", "Elixir"),
                    ("flow9", "Flow9"),
                    ("freemarker2", "FreeMarker 2"),
                    ("fsharp", "F#"),
                    ("go", "Go"),
                    ("graphql", "GraphQL"),
                    ("handlebars", "Handlebars"),
                    ("hcl", "HCL"),
                    ("html", "HTML"),
                    ("ini", "INI"),
                    ("java", "Java"),
                    ("javascript", "JavaScript"),
                    ("julia", "Julia"),
                    ("kotlin", "Kotlin"),
                    ("less", "Less"),
                    ("lexon", "Lexon"),
                    ("liquid", "Liquid"),
                    ("lua", "Lua"),
                    ("m3", "M3"),
                    ("markdown", "Markdown"),
                    ("mdx", "MDX"),
                    ("mips", "MIPS"),
                    ("msdax", "DAX"),
                    ("mysql", "MySQL"),
                    ("objective-c", "Objective-C"),
                    ("pascal", "Pascal"),
                    ("pascaligo", "PascaLIGO"),
                    ("perl", "Perl"),
                    ("pgsql", "PostgreSQL"),
                    ("php", "PHP"),
                    ("pla", "PLA"),
                    ("plaintext", "Plain Text"),
                    ("postiats", "Postiats"),
                    ("powerquery", "Power Query"),
                    ("powershell", "PowerShell"),
                    ("protobuf", "Protobuf"),
                    ("pug", "Pug"),
                    ("python", "Python"),
                    ("qsharp", "Q#"),
                    ("r", "R"),
                    ("razor", "Razor"),
                    ("redis", "Redis"),
                    ("redshift", "Amazon Redshift"),
                    ("restructuredtext", "reStructuredText"),
                    ("ruby", "Ruby"),
                    ("rust", "Rust"),
                    ("sb", "Small Basic"),
                    ("scala", "Scala"),
                    ("scheme", "Scheme"),
                    ("scss", "SCSS"),
                    ("shell", "Shell"),
                    ("solidity", "Solidity"),
                    ("sophia", "Sophia"),
                    ("sparql", "SPARQL"),
                    ("sql", "SQL"),
                    ("st", "Structured Text"),
                    ("swift", "Swift"),
                    ("systemverilog", "SystemVerilog"),
                    ("tcl", "Tcl"),
                    ("twig", "Twig"),
                    ("typescript", "TypeScript"),
                    ("typespec", "TypeSpec"),
                    ("vb", "Visual Basic"),
                    ("wgsl", "WGSL"),
                    ("xml", "XML"),
                    ("yaml", "YAML"),
                ],
            )
            .admin(FieldAdmin::new().hidden(true))
            .default_value("abap"),
        )
        .field(
            code("code")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some(Component::with_props(
                        "@payloadcms/richtext-lexical/client#CodeComponent",
                        document! {},
                    )),
                    ..FieldComponents::default()
                }))
                .label(""),
        )
}

fn payload_code() -> Block {
    Block::new("PayloadCode")
        .admin(
            BlockAdmin::new()
                .components([(
                    "Block".to_string(),
                    Component::with_props(
                        "@payloadcms/richtext-lexical/client#CodeBlockBlockComponent",
                        document! {
                            "languages": {
                                "js": "JavaScript",
                                "ts": "TypeScript",
                                "json": "JSON",
                                "plaintext": "Plain Text",
                            },
                        },
                    ),
                )])
                .jsx("@payloadcms/richtext-lexical/client#codeConverterClient"),
        )
        .jsx(code_converter())
        .field(
            select(
                "language",
                [
                    ("js", "JavaScript"),
                    ("ts", "TypeScript"),
                    ("json", "JSON"),
                    ("plaintext", "Plain Text"),
                ],
            )
            .admin(FieldAdmin::new().hidden(true))
            .default_value("ts"),
        )
        .field(
            code("code")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some(Component::with_props(
                        "@payloadcms/richtext-lexical/client#CodeComponent",
                        document! {
                            "slug": "PayloadCode",
                            "defaultLanguage": "ts",
                            "languages": {
                                "js": "JavaScript",
                                "ts": "TypeScript",
                                "json": "JSON",
                                "plaintext": "Plain Text",
                            },
                            "typescript": {
                                "fetchTypes": [
                                    {
                                        "url": "https://unpkg.com/payload@3.59.0-internal.8435f3c/dist/index.bundled.d.ts",
                                        "filePath": "file:///node_modules/payload/index.d.ts",
                                    },
                                    {
                                        "url": "https://unpkg.com/@types/react@19.1.17/index.d.ts",
                                        "filePath": "file:///node_modules/@types/react/index.d.ts",
                                    },
                                ],
                                "paths": {
                                    "payload": ["file:///node_modules/payload/index.d.ts"],
                                    "react": ["file:///node_modules/@types/react/index.d.ts"],
                                },
                                "typeRoots": ["node_modules/@types", "node_modules/payload"],
                                "enableSemanticValidation": true,
                            },
                        },
                    )),
                    ..FieldComponents::default()
                }))
                .label(""),
        )
}

pub fn lexical_fully_featured() -> Collection {
    Collection::new("lexical-fully-featured")
        .after_read(return_null_items_for_block_state_regression)
        .labels(Labels::new(
            "Lexical Fully Featured",
            "Lexical Fully Featured",
        ))
        .field(
            rich_text("richText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.extend([
                    tree_view_feature(),
                    fixed_toolbar_feature().into(),
                    table_feature(),
                    text_state_feature()
                        .state(json!({
                            "color": {
                                "text-red": {
                                    "css": {
                                        "color": "light-dark(oklch(0.577 0.245 27.325), oklch(0.704 0.191 22.216))",
                                    },
                                    "label": "Red",
                                },
                                "text-orange": {
                                    "css": {
                                        "color": "light-dark(oklch(0.646 0.222 41.116), oklch(0.75 0.183 55.934))",
                                    },
                                    "label": "Orange",
                                },
                                "text-yellow": {
                                    "css": {
                                        "color": "light-dark(oklch(0.554 0.135 66.442), oklch(0.905 0.182 98.111))",
                                    },
                                    "label": "Yellow",
                                },
                                "text-green": {
                                    "css": {
                                        "color": "light-dark(oklch(0.527 0.154 150.069), oklch(0.792 0.209 151.711))",
                                    },
                                    "label": "Green",
                                },
                                "text-blue": {
                                    "css": {
                                        "color": "light-dark(oklch(0.546 0.245 262.881), oklch(0.707 0.165 254.624))",
                                    },
                                    "label": "Blue",
                                },
                                "text-purple": {
                                    "css": {
                                        "color": "light-dark(oklch(0.558 0.288 302.321), oklch(0.714 0.203 305.504))",
                                    },
                                    "label": "Purple",
                                },
                                "text-pink": {
                                    "css": {
                                        "color": "light-dark(oklch(0.592 0.249 0.584), oklch(0.718 0.202 349.761))",
                                    },
                                    "label": "Pink",
                                },
                            },
                            "backgroundColor": {
                                "bg-red": {
                                    "css": {
                                        "background-color": "light-dark(oklch(0.704 0.191 22.216), oklch(0.577 0.245 27.325))",
                                    },
                                    "label": "Red",
                                },
                                "bg-orange": {
                                    "css": {
                                        "background-color": "light-dark(oklch(0.75 0.183 55.934), oklch(0.646 0.222 41.116))",
                                    },
                                    "label": "Orange",
                                },
                                "bg-yellow": {
                                    "css": {
                                        "background-color": "light-dark(oklch(0.905 0.182 98.111), oklch(0.554 0.135 66.442))",
                                    },
                                    "label": "Yellow",
                                },
                                "bg-green": {
                                    "css": {
                                        "background-color": "light-dark(oklch(0.792 0.209 151.711), oklch(0.527 0.154 150.069))",
                                    },
                                    "label": "Green",
                                },
                                "bg-blue": {
                                    "css": {
                                        "background-color": "light-dark(oklch(0.707 0.165 254.624), oklch(0.546 0.245 262.881))",
                                    },
                                    "label": "Blue",
                                },
                                "bg-purple": {
                                    "css": {
                                        "background-color": "light-dark(oklch(0.714 0.203 305.504), oklch(0.558 0.288 302.321))",
                                    },
                                    "label": "Purple",
                                },
                                "bg-pink": {
                                    "css": {
                                        "background-color": "light-dark(oklch(0.718 0.202 349.761), oklch(0.592 0.249 0.584))",
                                    },
                                    "label": "Pink",
                                },
                            },
                        }))
                        .into(),
                    blocks_feature()
                        .block(code_block())
                        .block(payload_code())
                        .block(my_block())
                        .block(json_block())
                        .inline_block(my_inline_block())
                        .inline_block(inline_block_with_select())
                        .inline_block(inline_block_with_relationship())
                        .into(),
                ]);
                features
            })),
        )
        .versions(false)
}

fn my_block() -> Block {
    Block::new("myBlock")
        .field(text("someText"))
        .field(array("items").localized().field(text("label")))
}

fn json_block() -> Block {
    Block::new("jsonBlock").field(json("json"))
}

fn my_inline_block() -> Block {
    Block::new("myInlineBlock")
        .field(text("someText"))
        .field(array("items").field(text("label")))
}

fn inline_block_with_select() -> Block {
    Block::new("inlineBlockWithSelect")
        .interface_name("InlineBlockWithSelect")
        .field(
            select("styles", [("opt1", "Option 1"), ("opt2", "Option 2")])
                .has_many(true)
                .default_value(json!([])),
        )
}

fn inline_block_with_relationship() -> Block {
    Block::new("inlineBlockWithRelationship").field(
        relationship("relationship", "text-fields").admin(FieldAdmin::new().appearance("drawer")),
    )
}
