use cargohold::{
    Block, Cms, Collection, Config, Create, Document, FieldKind, LocalApi, Memory, Relation,
    RequestOptions, Result, RichTextPopulationArgs, Select, UrlArgs, Value, document, json,
    relationship, rich_text, start, text,
};
use cargohold_richtext::{blocks_feature, lexical, link_feature, relationship_feature};

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

fn to_pages() -> Relation {
    Relation::One("pages".into())
}

async fn setup() -> Cms {
    let no_title: Select = document! { "title": false }.into();
    let pages = Collection::new("pages")
        .authorship(false)
        .versions(false)
        .timestamps(false)
        .create_access(|_| true)
        .read_access(|_| true)
        .default_populate(no_title)
        .frontend_url(async |args: UrlArgs| -> Result<_> {
            Ok(args.data["slug"].as_str().map(|slug| format!("/{slug}")))
        })
        .field(text("slug"))
        .field(text("title"))
        .field(relationship("next", to_pages()));
    let teaser = Block::new("teaser")
        .field(relationship("page", to_pages()))
        .field(rich_text("inner"));
    let editor = lexical()
        .feature(blocks_feature().block(teaser))
        .feature(link_feature())
        .feature(relationship_feature().max_depth(1));
    let posts = Collection::new("posts").field(rich_text("body").editor(editor));
    let config = Config::new("secret", Memory)
        .editor(lexical())
        .collection(pages)
        .collection(posts);
    start(config).await.unwrap()
}

async fn page(cms: &Cms, slug: &str, next: Value) -> Value {
    let data = document! { "slug": slug, "title": slug.to_uppercase(), "next": next };
    let page = cms.create(Create::new("pages", data)).await.unwrap();
    page["id"].clone()
}

async fn populated(cms: &Cms, value: &Value, depth: i64) -> Value {
    let posts = cms.collection("posts").unwrap();
    let field = posts
        .fields
        .iter()
        .find(|field| field.name() == Some("body"));
    let field = field.unwrap().clone();
    let FieldKind::RichText(kind) = &field.kind else {
        panic!("body is no rich text");
    };
    let editor = kind.editor.clone().unwrap();
    let args = RichTextPopulationArgs {
        value: value.clone(),
        req: cms.request(RequestOptions::default()),
        field,
        parent_is_localized: false,
        sibling_data: Document::new(),
        depth,
        draft: false,
    };
    let value = editor.populate_graphql(args).await.unwrap();
    value["root"]["children"].clone()
}

#[test]
fn populates_nodes_for_graphql() {
    run(async {
        let cms = setup().await;
        let last = page(&cms, "last", Value::Null).await;
        let middle = page(&cms, "middle", last.clone()).await;
        let first = page(&cms, "first", middle.clone()).await;
        let node = |id: &Value| json!({ "type": "relationship", "relationTo": "pages", "value": id, "version": 2 });
        let link_node = |kind: &str| {
            json!({
                "type": kind,
                "fields": { "linkType": "internal", "doc": { "relationTo": "pages", "value": first } },
                "children": [],
            })
        };
        let block = json!({
            "type": "block",
            "fields": {
                "id": "one",
                "blockType": "teaser",
                "page": first,
                "inner": { "root": { "type": "root", "children": [node(&first)] } },
            },
        });
        let value = json!({
            "root": {
                "type": "root",
                "children": [
                    node(&first),
                    node(&json!("none")),
                    { "type": "paragraph", "children": [link_node("link"), link_node("autolink")] },
                    block,
                ],
            },
        });
        assert_eq!(populated(&cms, &value, 0).await, value["root"]["children"]);

        let last_id = last;
        let last = json!({ "id": last_id, "slug": "last", "next": null });
        let to_last = |last: &Value| json!({ "id": middle, "slug": "middle", "next": last });
        let to_middle = |last| json!({ "id": first, "slug": "first", "next": to_last(last) });
        for (depth, last) in [(1, &last_id), (2, &last)] {
            let nodes = populated(&cms, &value, depth).await;
            let near = json!({
                "id": first,
                "slug": "first",
                "title": "FIRST",
                "next": to_last(&last_id),
            });
            assert_eq!(nodes[0]["value"], near, "relationship at depth {depth}");
            assert_eq!(nodes[1]["value"], Value::Null, "missing at depth {depth}");
            let far = to_middle(last);
            let link = &nodes[2]["children"][0]["fields"]["doc"];
            assert_eq!(link["value"], far, "link at depth {depth}");
            assert_eq!(link["frontendURL"], "/first");
            assert_eq!(nodes[2]["children"][1], link_node("autolink"));
            let block = &nodes[3]["fields"];
            assert_eq!(block["page"], far, "block at depth {depth}");
            let inner = &block["inner"]["root"]["children"][0]["value"];
            assert_eq!(inner, &far, "rich text in a block at depth {depth}");
        }
    });
}
