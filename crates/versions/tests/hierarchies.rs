mod common;

use cargohold::{
    Cms, Collection, CollectionAdmin, CollectionSpecific, Config, Create, DeleteById, Document,
    DocumentExt, Find, FindById, Hierarchy, HierarchyAdmin, Id, LocalApi, Memory, RequestOptions,
    UpdateById,
    db::{self, DbContext},
    document, field, relationship, start, text,
};
use cargohold_versions::hierarchy::{LoadTree, LoadedParent, ancestors, load_tree};
use common::watch;

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

fn pages(hierarchy: Hierarchy) -> Collection {
    Collection::new("pages")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .hierarchy(hierarchy.parent_field_name("parent"))
}

async fn cms(pages: Collection) -> Cms {
    start(Config::new("secret", Memory).collection(pages))
        .await
        .unwrap()
}

fn with_paths(id: &Id) -> FindById {
    FindById::new("pages", id.clone())
        .override_access(true)
        .depth(0)
        .context(document! { "computeHierarchyPaths": true })
}

async fn create(cms: &Cms, title: &str, parent: Option<&Id>) -> Id {
    let data = document! { "title": title, "parent": parent };
    let args = Create::new("pages", data).override_access(true);
    cms.create(args).await.unwrap().id().unwrap()
}

async fn set_parent(cms: &Cms, id: &Id, parent: &Id) {
    let update = db::UpdateOne {
        filter: field("id").equals(id.clone()),
        ..db::UpdateOne::new("pages", document! { "parent": parent })
    };
    let context = DbContext::default();
    cms.db.update_one(&context, update).await.unwrap();
}

fn find() -> Find {
    Find::new("pages").override_access(true).sort("id")
}

fn texts(docs: &[Document], name: &str) -> Vec<String> {
    let texts = docs.iter().map(|doc| doc.text(name).unwrap_or_default());
    texts.map(Into::into).collect()
}

#[test]
fn ancestors_are_read_once_for_all_documents() {
    run(async {
        let (cms, watched) = watch(&cms(pages(Hierarchy::new())).await);
        let root = create(&cms, "Products", None).await;
        let mut leaves = Vec::new();
        for title in ["Electronics", "Clothing"] {
            let group = create(&cms, title, Some(&root)).await;
            for number in 1..=5 {
                leaves.push(create(&cms, &format!("Item {number}"), Some(&group)).await);
            }
        }
        watched.clear();
        let args = find()
            .filter(field("id").is_in(leaves))
            .depth(0)
            .context(document! { "computeHierarchyPaths": true });
        let docs = cms.find(args).await.unwrap().docs;
        assert_eq!(watched.count("find"), 3);
        let paths = texts(&docs, "_h_slugPath");
        assert_eq!(paths[0], "products/electronics/item-1");
        assert_eq!(paths[9], "products/clothing/item-5");
        assert_eq!(texts(&docs, "_h_titlePath")[9], "Products/Clothing/Item 5");
    });
}

#[test]
fn a_parent_below_the_document_is_refused() {
    run(async {
        let cms = cms(pages(Hierarchy::new())).await;
        let root = create(&cms, "root", None).await;
        let child = create(&cms, "child", Some(&root)).await;
        let leaf = create(&cms, "leaf", Some(&child)).await;
        for parent in [&root, &child, &leaf] {
            let data = document! { "parent": parent };
            let args = UpdateById::new("pages", root.clone(), data).override_access(true);
            let error = cms.update_by_id(args).await.unwrap_err();
            assert_eq!(error.status, 400);
        }
        let args = UpdateById::new("pages", leaf.clone(), document! { "parent": &root });
        cms.update_by_id(args.override_access(true)).await.unwrap();
    });
}

#[test]
fn a_parent_without_an_id_is_refused() {
    run(async {
        let hierarchy = Hierarchy::new().collection_specific(CollectionSpecific {
            field_name: Some("types".into()),
        });
        let posts = Collection::new("posts").field(relationship("_h_pages", "pages"));
        let config = Config::new("secret", Memory)
            .collection(pages(hierarchy))
            .collection(posts);
        let cms = start(config).await.unwrap();
        for (slug, data, message) in [
            (
                "pages",
                document! { "parent": [1] },
                "Choose a different parent. This selection would create a loop.",
            ),
            (
                "posts",
                document! { "parent": 1.5 },
                "Hierarchy item with ID 1.5 not found",
            ),
        ] {
            let args = Create::new(slug, data).override_access(true);
            let error = cms.create(args).await.unwrap_err();
            assert_eq!(error.status, 400);
            assert_eq!(
                error.data.as_ref().unwrap()["errors"][0]["message"],
                message
            );
        }
    });
}

#[test]
fn the_id_of_a_parent_may_be_text() {
    run(async {
        let cms = cms(pages(Hierarchy::new())).await;
        let root = create(&cms, "root", None).await;
        let leaf = create(&cms, "leaf", Some(&root.to_string().into())).await;
        let doc = cms.find_by_id(with_paths(&leaf)).await.unwrap().unwrap();
        assert_eq!(doc.get("parent"), Some(&root.into()));
        assert_eq!(doc.text("_h_slugPath"), Some("root/leaf"));
        let data = document! { "parent": leaf.to_string() };
        let update = UpdateById::new("pages", leaf, data).override_access(true);
        assert_eq!(cms.update_by_id(update).await.unwrap_err().status, 400);
    });
}

#[test]
fn a_path_ends_where_a_parent_cannot_be_read() {
    run(async {
        let (cms, watched) = watch(&cms(pages(Hierarchy::new())).await);
        let root = create(&cms, "root", None).await;
        let leaf = create(&cms, "leaf", Some(&root)).await;
        watched.fail("find", "the connection was closed");
        let doc = cms.find_by_id(with_paths(&leaf)).await.unwrap().unwrap();
        assert_eq!(doc.text("_h_slugPath"), Some("leaf"));
        let doc = cms.find_by_id(with_paths(&leaf)).await.unwrap().unwrap();
        assert_eq!(doc.text("_h_slugPath"), Some("root/leaf"));
    });
}

#[test]
fn parents_that_form_a_circle_in_the_database_end_the_path() {
    run(async {
        let cms = cms(pages(Hierarchy::new()).read_access(|_| true)).await;
        let first = create(&cms, "first", None).await;
        let second = create(&cms, "second", Some(&first)).await;
        set_parent(&cms, &first, &second).await;
        let doc = cms.find_by_id(with_paths(&second)).await.unwrap().unwrap();
        assert!(doc.text("_h_slugPath").unwrap().ends_with("first/second"));
        let req = cms.request(RequestOptions::default());
        assert_eq!(ancestors(&req, "pages", second).await.unwrap().len(), 2);
    });
}

#[test]
fn a_document_cannot_be_created_below_itself() {
    run(async {
        let cms = cms(pages(Hierarchy::new())).await;
        let Id::Number(first) = create(&cms, "first", None).await else {
            panic!("the ID is a number");
        };
        let data = document! { "title": "second", "parent": first + 1 };
        let args = Create::new("pages", data).override_access(true);
        assert_eq!(cms.create(args).await.unwrap_err().status, 400);
        let data = document! { "title": "second", "parent": "x" };
        let args = Create::new("pages", data).override_access(true);
        let error = cms.create(args).await.unwrap_err();
        assert_eq!(error.message, "The following field is invalid: Parent");
    });
}

#[test]
fn deleting_ends_when_parents_form_a_circle() {
    run(async {
        let cms = cms(pages(Hierarchy::new())).await;
        let own = create(&cms, "own", None).await;
        let first = create(&cms, "first", None).await;
        let second = create(&cms, "second", Some(&first)).await;
        create(&cms, "third", Some(&second)).await;
        set_parent(&cms, &own, &own).await;
        set_parent(&cms, &first, &second).await;
        for id in [own, first] {
            let args = DeleteById::new("pages", id).override_access(true);
            cms.delete_by_id(args).await.unwrap();
        }
        assert!(cms.find(find()).await.unwrap().docs.is_empty());
    });
}

#[test]
fn many_levels_are_deleted() {
    run(async {
        let cms = cms(pages(Hierarchy::new())).await;
        let mut ids = Vec::new();
        for _ in 0..500 {
            ids.push(create(&cms, "page", None).await);
        }
        for pair in ids.windows(2) {
            set_parent(&cms, &pair[1], &pair[0]).await;
        }
        let args = DeleteById::new("pages", ids[0].clone()).override_access(true);
        cms.delete_by_id(args).await.unwrap();
        assert!(cms.find(find()).await.unwrap().docs.is_empty());
    });
}

#[test]
fn a_tree_has_the_roots_and_the_children_of_open_documents() {
    run(async {
        let hierarchy = Hierarchy::new().admin(HierarchyAdmin {
            tree_limit: Some(2),
            ..HierarchyAdmin::default()
        });
        let cms = cms(pages(hierarchy).read_access(|_| true)).await;
        let root = create(&cms, "a", None).await;
        for title in ["b", "c"] {
            create(&cms, title, None).await;
        }
        let mut children = Vec::new();
        for title in ["a1", "a2", "a3", "a4", "a5"] {
            children.push(create(&cms, title, Some(&root)).await);
        }
        let req = cms.request(RequestOptions::default());
        let args = LoadTree {
            collection: "pages".into(),
            expanded: vec![root.to_string().into(), root.clone()],
            selected: Some(children[2].clone()),
            selected_parent: Some(root.clone()),
            ..LoadTree::default()
        };
        let tree = load_tree(&req, args).await.unwrap();
        assert_eq!(
            texts(&tree.docs, "title"),
            ["a", "b", "a1", "a2", "a3", "a4"]
        );
        let loaded = |loaded_count, total_docs| LoadedParent {
            has_more: true,
            loaded_count,
            total_docs,
        };
        assert_eq!(tree.loaded_parents["null"], loaded(2, 3));
        assert_eq!(tree.loaded_parents[&root.to_string()], loaded(4, 5));
        let error = load_tree(&req, LoadTree::default()).await.unwrap_err();
        assert_eq!(error.status, 500);
    });
}

#[test]
fn a_tree_can_show_only_what_may_hold_a_collection() {
    run(async {
        let hierarchy = Hierarchy::new().collection_specific(CollectionSpecific {
            field_name: Some("types".into()),
        });
        let item = |slug: &str| Collection::new(slug).field(relationship("_h_pages", "pages"));
        let config = Config::new("secret", Memory)
            .collection(pages(hierarchy).read_access(|_| true))
            .collection(item("posts"))
            .collection(item("photos"));
        let cms = start(config).await.unwrap();
        for (title, types) in [
            ("any", vec![]),
            ("both", vec!["posts", "photos"]),
            ("photos", vec!["photos"]),
            ("posts", vec!["posts"]),
        ] {
            let data = document! { "title": title, "types": types };
            let args = Create::new("pages", data).override_access(true);
            cms.create(args).await.unwrap();
        }
        let req = cms.request(RequestOptions::default());
        for (types, filter, expected) in [
            (vec!["posts"], None, vec!["any", "both", "posts"]),
            (vec!["pages"], None, vec!["any", "both", "photos", "posts"]),
            (
                vec!["pages", "photos"],
                Some(field("title").not_equals("any")),
                vec!["both", "photos"],
            ),
        ] {
            let args = LoadTree {
                collection: "pages".into(),
                filter,
                types: types.into_iter().map(Into::into).collect(),
                ..LoadTree::default()
            };
            let tree = load_tree(&req, args).await.unwrap();
            assert_eq!(texts(&tree.docs, "title"), expected);
            assert!(!tree.loaded_parents["null"].has_more);
        }
    });
}

#[test]
fn ancestors_start_at_the_root_and_follow_the_access_rules() {
    run(async {
        let pages = pages(Hierarchy::new()).read_access(|_| field("title").not_equals("hidden"));
        let cms = cms(pages).await;
        let hidden = create(&cms, "hidden", None).await;
        let shown = create(&cms, "shown", Some(&hidden)).await;
        let leaf = create(&cms, "", Some(&shown)).await;
        let req = cms.request(RequestOptions::default());
        let found = ancestors(&req, "pages", leaf.clone()).await.unwrap();
        let titles: Vec<_> = found
            .iter()
            .map(|ancestor| ancestor.title.as_str())
            .collect();
        assert_eq!(titles, ["shown", leaf.to_string().as_str()]);
        assert_eq!(found[1].id, leaf);
        assert!(ancestors(&req, "users", leaf).await.is_err());
    });
}
