use cargohold::{
    Block, Collection, json, rich_text,
    richtext::{blocks_feature, lexical},
    text,
};

pub fn lexical_copy_paste() -> Collection {
    Collection::new("lexical-copy-paste")
        .field(
            rich_text("sourceBlock")
                .default_value(json!({
                    "root": {
                        "type": "root",
                        "children": [
                            {
                                "type": "paragraph",
                                "children": [
                                    {
                                        "type": "text",
                                        "detail": 0,
                                        "format": 0,
                                        "mode": "normal",
                                        "style": "",
                                        "text": "Before block",
                                        "version": 1,
                                    },
                                ],
                                "direction": null,
                                "format": "",
                                "indent": 0,
                                "textFormat": 0,
                                "textStyle": "",
                                "version": 1,
                            },
                            {
                                "type": "block",
                                "version": 2,
                                "format": "",
                                "fields": {
                                    "id": "507f1f77bcf86cd799439011",
                                    "blockType": "copyPasteBlock",
                                    "text": "Copied block content",
                                },
                            },
                            {
                                "type": "paragraph",
                                "children": [
                                    {
                                        "type": "text",
                                        "detail": 0,
                                        "format": 0,
                                        "mode": "normal",
                                        "style": "",
                                        "text": "After block",
                                        "version": 1,
                                    },
                                ],
                                "direction": null,
                                "format": "",
                                "indent": 0,
                                "textFormat": 0,
                                "textStyle": "",
                                "version": 1,
                            },
                        ],
                        "direction": null,
                        "format": "",
                        "indent": 0,
                        "version": 1,
                    },
                }))
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.push(blocks_feature().block(copy_paste_block()).into());
                    features
                })),
        )
        .field(
            rich_text("sourceReference")
                .default_value(json!({
                    "root": {
                        "type": "root",
                        "children": [
                            {
                                "type": "paragraph",
                                "children": [
                                    {
                                        "type": "text",
                                        "detail": 0,
                                        "format": 0,
                                        "mode": "normal",
                                        "style": "",
                                        "text": "Before block",
                                        "version": 1,
                                    },
                                ],
                                "direction": null,
                                "format": "",
                                "indent": 0,
                                "textFormat": 0,
                                "textStyle": "",
                                "version": 1,
                            },
                            {
                                "type": "block",
                                "version": 2,
                                "format": "",
                                "fields": {
                                    "id": "507f1f77bcf86cd799439011",
                                    "blockType": "nestedBlock",
                                    "text": "Copied block content",
                                },
                            },
                            {
                                "type": "paragraph",
                                "children": [
                                    {
                                        "type": "text",
                                        "detail": 0,
                                        "format": 0,
                                        "mode": "normal",
                                        "style": "",
                                        "text": "After block",
                                        "version": 1,
                                    },
                                ],
                                "direction": null,
                                "format": "",
                                "indent": 0,
                                "textFormat": 0,
                                "textStyle": "",
                                "version": 1,
                            },
                        ],
                        "direction": null,
                        "format": "",
                        "indent": 0,
                        "version": 1,
                    },
                }))
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.push(blocks_feature().block("nestedBlock").into());
                    features
                })),
        )
        .field(rich_text("target").editor(lexical().features_with(|args| {
            let mut features = args.default_features;
            features.push(blocks_feature().block(allowed_block()).into());
            features
        })))
}

fn copy_paste_block() -> Block {
    Block::new("copyPasteBlock").field(text("text"))
}

fn allowed_block() -> Block {
    Block::new("allowedBlock").field(text("text"))
}
