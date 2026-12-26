use std::{
    env, fs, process,
    sync::{Arc, Mutex},
};

use cargohold::{
    Auth, Body, Cms, Collection, Config, Create, Document, DocumentExt, File, Find, FindById, Id,
    LocalApi, Memory, RunJobs, User, Value, document, field, group, handle, json, number,
    plugins::import_export::{
        ExportBatchArgs, ExportOptions, FieldTransformArgs, ImportBatchArgs,
        ImportExportCollection, ImportExportField, ImportExportOptions, ImportOptions,
        ImportedBatchArgs, Limit, import_export_plugin,
    },
    start, text,
};
use http::{Request, StatusCode};

#[derive(Clone, Default)]
struct Calls(Arc<Mutex<Vec<Value>>>);

impl Calls {
    fn add(&self, call: Value) {
        self.0.lock().unwrap().push(call);
    }

    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

struct Site {
    calls: Calls,
    cms: Cms,
    directory: String,
    token: String,
    user: User,
}

fn lower_case(args: FieldTransformArgs) -> Option<Value> {
    Some(args.value.as_str()?.to_lowercase().into())
}

fn posts(slug: &str) -> Collection {
    Collection::new(slug)
        .field(text("title"))
        .field(text("secret"))
        .field(number("count"))
        .field(text("email").before_import(lower_case))
        .field(group("group").field(text("ignored").disable_import_export()))
        .versions(false)
}

fn options(slug: &str, directory: &str, calls: &Calls) -> ImportExportCollection {
    let own = |part: &str| {
        let slug = format!("{slug}-{part}");
        let directory = directory.to_owned();
        move |collection: Collection| {
            let mut collection = collection.field(text("ref"));
            collection.slug = slug.clone();
            let upload = collection.upload.get().unwrap().clone();
            collection.upload = upload.static_dir(&*directory).into();
            collection
        }
    };
    let is_direct = slug == "posts";
    let (before, after) = (calls.clone(), calls.clone());
    let export = ExportOptions::new()
        .batch_size(2)
        .disable_jobs_queue(is_direct)
        .before(move |args: ExportBatchArgs| {
            let mut data = args.data;
            for row in &mut data {
                row.shift_remove("secret");
            }
            before.add(json!([
                "before export",
                args.batch_number,
                args.total_batches,
                args.format,
                args.export_doc,
                args.original_data,
            ]));
            data
        })
        .after(move |args: ExportBatchArgs| {
            after.add(json!(["after export", args.batch_number, args.export_doc]));
        })
        .override_collection(own("export"));
    let (before, after) = (calls.clone(), calls.clone());
    let import = ImportOptions::new()
        .batch_size(2)
        .disable_jobs_queue(is_direct)
        .before(move |args: ImportBatchArgs| {
            before.add(json!([
                "before import",
                args.batch_number,
                args.total_batches,
                args.format,
                args.import_doc,
                args.original_data,
            ]));
            let end = args.import_doc.text("ref").unwrap_or_default().to_owned();
            let mut data = args.data;
            for row in &mut data {
                let title = row.text("title").unwrap_or_default();
                let title = format!("{title}_imported{end}");
                row.insert("title".into(), title.into());
            }
            data
        })
        .after(move |args: ImportedBatchArgs| {
            after.add(json!([
                "after import",
                args.batch_number,
                args.import_doc,
                args.original_data,
                args.result.imported,
                args.result.errors.len(),
            ]));
        })
        .override_collection(own("import"));
    ImportExportCollection::new(slug)
        .export(export)
        .import(import)
}

impl Site {
    async fn start(name: &str) -> Self {
        let directory = env::temp_dir().join(format!("import_export_{name}_{}", process::id()));
        let directory = directory.to_str().unwrap().to_owned();
        let calls = Calls::default();
        let limit = ExportOptions::new().limit(Limit::function(async |_| 2));
        let limited = ImportExportCollection::new("limited").export(limit);
        let users = Collection::new("users").auth(Auth::default());
        let mut config = Config::new("secret", Memory)
            .collections([users, posts("posts"), posts("queued"), posts("limited")])
            .plugin(import_export_plugin(
                ImportExportOptions::new().collections([
                    options("posts", &directory, &calls),
                    options("queued", &directory, &calls),
                    limited,
                ]),
            ));
        config.settings.auth.password_hash_iterations = 100_000;
        let cms = start(config).await.unwrap();
        let login = json!({ "email": "dev@example.com", "password": "a long password" });
        let Value::Object(data) = login.clone() else {
            unreachable!()
        };
        let user = cms.create(Create::new("users", data).override_access(true));
        let user = User::new("users", user.await.unwrap());
        let mut site = Self {
            calls,
            cms,
            directory,
            token: String::new(),
            user,
        };
        let (_, answer) = site.post("users/login", login).await;
        let answer: Value = serde_json::from_str(&answer).unwrap();
        site.token = answer["token"].as_str().unwrap().into();
        site
    }

    async fn post(&self, path: &str, body: Value) -> (StatusCode, String) {
        let request = Request::post(format!("http://localhost:3000/api/{path}"))
            .header("host", "localhost:3000")
            .header("authorization", format!("JWT {}", self.token))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()));
        let response = handle(&self.cms, request.unwrap()).await;
        let status = response.status();
        let body = response.into_body().collect(usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn create(&self, collection: &str, data: Document, file: Option<File>) -> Id {
        let mut create = Create::new(collection, data)
            .override_access(true)
            .user(self.user.clone());
        create.file = file;
        self.cms.create(create).await.unwrap().id().unwrap()
    }

    async fn export(&self, collection: &str, data: Document) -> (Id, String) {
        let id = self.create(collection, data, None).await;
        self.run_jobs().await;
        let export = self.read(collection, &id).await;
        let name = export.text("filename").unwrap();
        let text = fs::read_to_string(format!("{}/{name}", self.directory));
        (id, text.unwrap())
    }

    async fn import(&self, collection: &str, name: &str, content: &str) -> Document {
        let target = collection.strip_suffix("-import").unwrap();
        let data = document! { "collectionSlug": target, "importMode": "create", "ref": "_r" };
        let mimetype = match name.ends_with(".csv") {
            true => "text/csv",
            false => "application/json",
        };
        let file = File {
            name: name.into(),
            mimetype: mimetype.into(),
            size: content.len() as u64,
            data: content.to_owned().into(),
            ..File::default()
        };
        let id = self.create(collection, data, Some(file)).await;
        self.run_jobs().await;
        self.read(collection, &id).await
    }

    async fn run_jobs(&self) {
        let run = RunJobs::new().override_access(true).silent(true);
        self.cms.run(run).await.unwrap();
    }

    async fn read(&self, collection: &str, id: &Id) -> Document {
        let find = FindById::new(collection, id.clone()).override_access(true);
        self.cms.find_by_id(find).await.unwrap().unwrap()
    }

    async fn titles(&self, collection: &str) -> Vec<Value> {
        let find = Find::new(collection).override_access(true).sort("title");
        let docs = self.cms.find(find).await.unwrap().docs;
        docs.iter().map(|doc| doc["title"].clone()).collect()
    }
}

fn run(name: &str, test: impl AsyncFnOnce(&Site)) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let site = Site::start(name).await;
        test(&site).await;
        let _ = fs::remove_dir_all(&site.directory);
    });
}

#[test]
fn functions_get_every_batch_of_an_export() {
    run("export", async |site| {
        for (collection, is_queued) in [("posts", false), ("queued", true)] {
            for number in 1..=3 {
                let title = format!("Post {number}");
                let data = document! { "title": title, "secret": "hidden", "count": number };
                site.create(collection, data, None).await;
            }
            let data = document! {
                "collectionSlug": collection,
                "fields": ["title", "secret"],
                "format": "csv",
                "limit": 3,
                "ref": "first",
                "sort": "title",
            };
            let (id, text) = site.export(&format!("{collection}-export"), data).await;
            assert_eq!(text, "\u{feff}title\nPost 1\nPost 2\nPost 3\n");

            let calls = site.calls.take();
            let kinds: Vec<_> = calls.iter().map(|call| json!([call[0], call[1]])).collect();
            let expected = [
                json!(["before export", 1]),
                json!(["after export", 1]),
                json!(["before export", 2]),
                json!(["after export", 2]),
            ];
            assert_eq!(kinds, expected);
            assert_eq!(calls[0][2], 2);
            assert_eq!(calls[0][3], "csv");
            let original = calls[0][5].as_array().unwrap();
            assert_eq!(original.len(), 2);
            assert_eq!(original[0]["secret"], "hidden");
            for (call, doc) in [(0, 4), (1, 2), (2, 4), (3, 2)] {
                let export = &calls[call][doc];
                assert_eq!(export["ref"], "first");
                let saved = if is_queued { json!(id) } else { Value::Null };
                assert_eq!(export.get("id").cloned().unwrap_or_default(), saved);
            }
        }
    });
}

#[test]
fn functions_get_every_batch_of_an_import() {
    run("import", async |site| {
        for collection in ["posts", "queued"] {
            let own = format!("{collection}-import");
            let rows = "title,email,group_ignored\nA,A@X.CH,no\nB,B@X.CH,no\nC,C@X.CH,no\n";
            let import = site.import(&own, "rows.csv", rows).await;
            assert_eq!(import["status"], "completed");
            assert_eq!(import["summary"]["imported"], 3);
            let titles = ["A_imported_r", "B_imported_r", "C_imported_r"];
            assert_eq!(site.titles(collection).await, titles);
            let find = Find::new(collection).filter(field("email").equals("a@x.ch"));
            let found = site.cms.find(find.override_access(true)).await.unwrap();
            assert_eq!(found.docs.len(), 1);
            assert!(found.docs[0]["group"].get("ignored").is_none());

            let calls = site.calls.take();
            let kinds: Vec<_> = calls.iter().map(|call| json!([call[0], call[1]])).collect();
            let expected = [
                json!(["before import", 1]),
                json!(["after import", 1]),
                json!(["before import", 2]),
                json!(["after import", 2]),
            ];
            assert_eq!(kinds, expected);
            assert_eq!(calls[0][2], 2);
            assert_eq!(calls[0][3], "csv");
            assert_eq!(calls[0][5][0]["email"], "A@X.CH");
            assert_eq!(calls[1][3][1]["email"], "B@X.CH");
            assert_eq!([&calls[1][4], &calls[3][4]], [2, 1]);
            assert_eq!(calls[1][5], 0);
            for (call, doc) in [(0, 4), (1, 2), (2, 4), (3, 2)] {
                assert_eq!(calls[call][doc]["id"], import["id"]);
                assert_eq!(calls[call][doc]["ref"], "_r");
            }
        }

        let rows = json!([{ "title": "D", "email": "D@X.CH" }]).to_string();
        let import = site.import("posts-import", "rows.json", &rows).await;
        assert_eq!(import["status"], "completed");
        let calls = site.calls.take();
        assert_eq!(calls[0][3], "json");
        assert_eq!(calls[0][5], json!([{ "title": "D", "email": "D@X.CH" }]));
        assert_eq!(calls[1][3], calls[0][5]);
    });
}

#[test]
fn downloads_and_previews_pass_the_submitted_form() {
    run("download", async |site| {
        let data = document! { "title": "Post", "secret": "hidden" };
        site.create("posts", data, None).await;
        let form = json!({
            "id": "not-an-id",
            "draft": "editor-draft",
            "previewLimit": "editor-limit",
            "ref": "form",
            "userID": "editor-id",
        });
        let expected = |mut doc: Value| {
            let doc = doc.as_object_mut().unwrap();
            doc.shift_remove("id");
            Value::Object(doc.clone())
        };

        let mut data = form.clone();
        for (name, value) in [
            ("collectionSlug", json!("posts")),
            ("fields", json!(["title"])),
            ("format", json!("csv")),
        ] {
            data[name] = value;
        }
        let (status, text) = site
            .post("posts-export/download", json!({ "data": data }))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(text, "\u{feff}title\nPost\n");
        let calls = site.calls.take();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0][4], expected(data.clone()));
        assert_eq!(calls[1][2], expected(data));

        let request = json!({
            "collectionSlug": "posts", "draft": "no", "format": "csv", "formData": form,
            "previewLimit": 10,
        });
        let (status, _) = site.post("posts-export/export-preview", request).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(site.calls.take()[0][4], expected(form.clone()));

        let request = json!({
            "collectionSlug": "posts", "fileData": "dGl0bGUKUHJldmlldw==", "format": "csv",
            "formData": form, "previewLimit": 10,
        });
        let (status, text) = site.post("posts-import/preview-data", request).await;
        assert_eq!(status, StatusCode::OK);
        let answer: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(answer["docs"], json!([{ "title": "Preview_importedform" }]));
        assert_eq!(site.calls.take()[0][4], expected(form));
    });
}

#[test]
fn the_limit_can_be_a_function() {
    run("limit", async |site| {
        for title in ["A", "B", "C"] {
            site.create("limited", document! { "title": title }, None)
                .await;
        }
        let data = json!({
            "collectionSlug": "limited", "fields": ["title"], "format": "json", "sort": "title",
        });
        let (status, text) = site.post("exports/download", json!({ "data": data })).await;
        assert_eq!(status, StatusCode::OK);
        let rows: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 2, "{rows}");
    });
}
