use cargohold::{Document, Value, document};
use cargohold_richtext::{
    HtmlArgs, HtmlConverters, HtmlOptions, HtmlPopulate, HtmlPopulateArgs, PlaintextArgs,
    PlaintextConverters, to_html, to_plaintext,
};
use serde_json::from_str;

fn word(node: &Document, name: &str) -> String {
    node["fields"][name].as_str().unwrap().into()
}

fn kind(node: &Document) -> &str {
    node["type"].as_str().unwrap()
}

fn converters() -> HtmlConverters {
    HtmlConverters::default()
        .block("banner", |args: HtmlArgs| {
            let parent = kind(&args.parent.node);
            let title = word(&args.node, "title");
            format!("<banner>{}{parent}{title}</banner>", args.child_index)
        })
        .inline_block("mention", |args: HtmlArgs| {
            let above = args.parent.parent.as_ref();
            let above = above.map_or("undefined", |parent| kind(&parent.node));
            let name = word(&args.node, "name");
            format!("@{name}{}{above}", kind(&args.parent.node))
        })
        .node("heading", |args: HtmlArgs| async move {
            let children = args.node["children"].as_array().unwrap();
            let children = args.nodes_to_html(children).await.join("|");
            format!(
                "<h9{}{} css=\"{}\">{}{children}</h9>",
                args.dir_attribute,
                args.style_attribute,
                args.css,
                kind(&args.parent.node)
            )
        })
        .unknown(|args: HtmlArgs| format!("<unknown>{}</unknown>", kind(&args.node)))
}

fn populate(args: HtmlPopulateArgs) -> Option<Document> {
    (args.id == 1.into()).then(|| {
        document! {
            "id": 1,
            "url": "/one",
            "filename": "one.png",
            "mimeType": "image/png",
        }
    })
}

fn without_ids(html: &str) -> String {
    let mut parts = html.split("id=\"");
    let mut clean: String = parts.next().unwrap_or_default().into();
    for part in parts {
        clean += &format!("id=\"uuid{}", &part[36..]);
    }
    let mut parts = clean.split("htmlFor=\"");
    let mut html: String = parts.next().unwrap_or_default().into();
    for part in parts {
        html += &format!("htmlFor=\"uuid{}", &part[36..]);
    }
    html
}

#[test]
fn html_and_plain_text_match_payload() {
    tokio::runtime::Runtime::new().unwrap().block_on(compare());
}

async fn compare() {
    let options = [
        HtmlOptions::default(),
        HtmlOptions {
            class_name: Some("own".into()),
            disable_indent: true,
            ..HtmlOptions::default()
        },
        HtmlOptions {
            disable_container: true,
            disable_text_align: true,
            ..HtmlOptions::default()
        },
        HtmlOptions {
            converters: converters(),
            populate: Some(HtmlPopulate::new(populate)),
            ..HtmlOptions::default()
        },
    ];
    let texts = [
        PlaintextConverters::default(),
        PlaintextConverters::default()
            .block("banner", |args: PlaintextArgs| {
                format!("[{}{}]", args.child_index, word(&args.node, "title"))
            })
            .node("link", |args: PlaintextArgs| {
                format!("({})", args.children())
            })
            .node("linebreak", |_| String::new()),
    ];
    for line in include_str!("payload/convert.jsonl").lines() {
        let (data, html, text): (Value, [String; 4], [String; 2]) = from_str(line).unwrap();
        for (options, html) in options.iter().zip(html) {
            let own = to_html(&data, options.clone()).await;
            assert_eq!(without_ids(&own), html, "{data}");
        }
        for (converters, text) in texts.iter().zip(text) {
            assert_eq!(to_plaintext(&data, converters), text, "{data}");
        }
    }
}
