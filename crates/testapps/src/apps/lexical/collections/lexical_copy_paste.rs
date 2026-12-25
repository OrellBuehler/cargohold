use cargohold::{Collection, json, rich_text};

// Not ported yet: source_block: editor (lexicalEditor), lexical/collections/LexicalCopyPaste/index.ts:69
// Not ported yet: source_reference: editor (lexicalEditor), lexical/collections/LexicalCopyPaste/index.ts:69
// Not ported yet: target: editor (lexicalEditor), lexical/collections/LexicalCopyPaste/index.ts:31
pub fn lexical_copy_paste() -> Collection {
    Collection::new("lexical-copy-paste")
        .field(rich_text("sourceBlock").default_value(json!({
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
        })))
        .field(rich_text("sourceReference").default_value(json!({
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
        })))
        .field(rich_text("target"))
}
