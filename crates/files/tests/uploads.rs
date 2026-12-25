use std::{
    env, fs,
    path::{Path, PathBuf},
};

use cargohold::{
    AfterChangeArgs, Cms, Collection, Config, Create, Delete, DeleteById, Document, DocumentExt,
    Duplicate, Error, File, Id, LocalApi, RequestOptions, Result, Start, Update, UpdateById,
    Upload, Value,
    db::{DbContext, Find, PushSchema},
    document, field, json, postgres, start_with, text,
};
use cargohold_files::file_from_url;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use tokio_postgres::NoTls;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x02\x08\x06\0\0\0";

struct Media {
    cms: Cms,
    directory: PathBuf,
}

impl Media {
    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.directory)
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    async fn create(&self, name: &str, title: &str) -> Result<Document> {
        let args = Create::new("media", document! { "title": title }).file(png(name));
        self.cms.create(args.override_access(true)).await
    }

    async fn update(&self, id: &Id, file: File) -> Result<Document> {
        let args = UpdateById::new("media", id.clone(), Document::new()).file(file);
        self.cms.update_by_id(args.override_access(true)).await
    }

    async fn versions(&self) -> Vec<Value> {
        let find = Find::new("media").sort(["id"]);
        let found = self.cms.db.find_versions(&DbContext::default(), find).await;
        let versions = found.unwrap().docs.into_iter();
        versions
            .map(|version| {
                json!([
                    version.at("version.filename"),
                    version.at("version.original.filename"),
                    version.at("version.original.url"),
                ])
            })
            .collect()
    }
}

fn png(name: &str) -> File {
    File {
        name: name.into(),
        mimetype: "image/png".into(),
        size: PNG.len() as u64,
        data: PNG.into(),
        ..File::default()
    }
}

fn media(directory: &Path) -> Collection {
    Collection::new("media")
        .authorship(false)
        .versions(false)
        .upload(Upload::new().static_dir(directory.to_str().unwrap()))
        .field(text("title"))
        .after_change(|args: AfterChangeArgs| match args.doc.text("title") {
            Some("fail") => Err(Error::internal("This title fails.")),
            _ => Ok(None),
        })
}

fn with_media<F: Future<Output = ()>>(
    name: &str,
    change: impl FnOnce(Collection) -> Collection,
    test: impl FnOnce(Media) -> F,
) {
    let url = env::var("DATABASE_URL").expect("DATABASE_URL points to a Postgres server");
    let directory = env::temp_dir().join(format!("{name}_{}", std::process::id()));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let (admin, connection) = tokio_postgres::connect(&url, NoTls).await.unwrap();
        tokio::spawn(connection);
        let drop = format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)");
        admin.execute(&drop, &[]).await.unwrap();
        let create = format!("CREATE DATABASE {name}");
        admin.execute(&create, &[]).await.unwrap();
        let (server, _) = url.rsplit_once('/').unwrap();
        let adapter = postgres(format!("{server}/{name}"));
        let config = Config::new("secret", adapter).collection(change(media(&directory)));
        let cms = start_with(config, Start::Development(PushSchema::default()))
            .await
            .unwrap();
        test(Media {
            cms: cms.clone(),
            directory: directory.clone(),
        })
        .await;
        cms.db.disconnect().await.unwrap();
        admin.execute(&drop, &[]).await.unwrap();
    });
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn an_upload_is_described_and_stored() {
    with_media(
        "files_stored",
        |media| media,
        async |media| {
            let doc = media.create("a b.jpg", "A").await.unwrap();
            let expected = document! {
                "title": "A", "filename": "a b.jpg", "url": "/api/media/file/a%20b.jpg",
                "mimeType": "image/png", "filesize": PNG.len(), "width": 3, "height": 2,
                "focalX": 50, "focalY": 50,
            };
            for (name, value) in expected {
                assert_eq!(doc.get(&name), Some(&value), "{name}");
            }
            let original = doc.at("original.filename").and_then(Value::as_str);
            assert_eq!(original, Some("a b.jpg"));
            assert_eq!(fs::read(media.directory.join("a b.jpg")).unwrap(), PNG);

            let second = media.create("a b.jpg", "B").await.unwrap();
            assert_eq!(second.text("filename"), Some("a b-1.jpg"));
            let args = Duplicate::new("media", second.id().unwrap()).override_access(true);
            let copy = media.cms.duplicate(args).await.unwrap();
            assert_eq!(copy.text("filename"), Some("a b-2.jpg"));
            assert_eq!(copy.text("title"), Some("B"));
            assert_eq!(media.names(), ["a b-1.jpg", "a b-2.jpg", "a b.jpg"]);

            let none = Create::new("media", Document::new()).override_access(true);
            let error = media.cms.create(none).await.unwrap_err();
            assert!(error.is("MissingFile"));
        },
    );
}

#[test]
fn a_file_is_read_from_an_address() {
    with_media(
        "files_from_url",
        |mut media| {
            let upload = Upload::new().skip_safe_fetch(true);
            media.upload = upload.static_dir("media").into();
            media
        },
        async |media| {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let server = format!("http://{}", listener.local_addr().unwrap());
            tokio::spawn(async move {
                loop {
                    let (mut stream, _) = listener.accept().await.unwrap();
                    let _ = stream.read(&mut [0; 4096]).await.unwrap();
                    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\n\
                         Content-Length: 5\r\nConnection: close\r\n\r\nhello";
                    stream.write_all(head.as_bytes()).await.unwrap();
                }
            });
            let req = media.cms.request(RequestOptions::default());
            let read = async |path: &str, name| {
                let url = format!("{server}{path}");
                let file = file_from_url(&req, "media", &url, name, false)
                    .await
                    .unwrap();
                assert_eq!((&file.data[..], file.size), (&b"hello"[..], 5));
                assert_eq!(file.mimetype, "text/plain");
                file.name
            };
            assert_eq!(read("/a/b%20c.txt?d=e", None).await, "b c.txt");
            assert_eq!(read("/", None).await, "upload");
            assert_eq!(read("/a%FF", None).await, "a%FF");
            assert_eq!(read("/a.txt", Some("b/c.txt")).await, "c.txt");

            let error = file_from_url(&req, "media", &server, None, true).await;
            let message = "Server-side URL uploads require upload.pasteURL.allowList.";
            assert_eq!(error.unwrap_err().message, message);
            let error = file_from_url(&req, "users", &server, None, false).await;
            let message = "This collection does not support file uploads.";
            assert_eq!(error.unwrap_err().message, message);
        },
    );
}

#[test]
fn files_of_a_failed_change_are_removed() {
    with_media(
        "files_failed",
        |media| media,
        async |media| {
            assert!(media.create("a.png", "fail").await.is_err());
            assert_eq!(media.names(), [""; 0]);

            let doc = media.create("a.png", "A").await.unwrap();
            let args = UpdateById::new("media", doc.id().unwrap(), document! { "title": "fail" });
            let args = args.file(png("b.png")).override_access(true);
            assert!(media.cms.update_by_id(args).await.is_err());
            assert_eq!(media.names(), ["a.png"]);
        },
    );
}

#[test]
fn files_go_with_their_document() {
    with_media(
        "files_replaced",
        |media| media,
        async |media| {
            let id = media.create("a.png", "A").await.unwrap().id().unwrap();
            media.create("b.png", "B").await.unwrap();
            let doc = media.update(&id, png("a.png")).await.unwrap();
            assert_eq!(doc.text("filename"), Some("a-1.png"));
            assert_eq!(media.names(), ["a-1.png", "b.png"]);

            let args = Update::new("media", document! { "filename": "../b.png", "url": "/b" });
            let args = args.filter(field("id").exists(true)).file(png("c.png"));
            let result = media.cms.update(args.clone().override_access(false)).await;
            assert_eq!(result.unwrap_err().message, "Invalid filename.");
            let mut args = args.override_access(true);
            args.data.clear();
            let result = media.cms.update(args).await.unwrap();
            assert_eq!(result.errors, []);
            assert_eq!(media.names(), ["c-1.png", "c.png"]);

            let args = DeleteById::new("media", id).override_access(true);
            media.cms.delete_by_id(args).await.unwrap();
            assert_eq!(media.names().len(), 1);
            let args = Delete::new("media").filter(field("id").exists(true));
            media.cms.delete(args.override_access(true)).await.unwrap();
            assert_eq!(media.names(), [""; 0]);
        },
    );
}

#[test]
fn replaced_files_stay_with_their_versions() {
    with_media(
        "files_versioned",
        |media| media.versions(true),
        async |media| {
            let id = media.create("a.png", "A").await.unwrap().id().unwrap();
            media.update(&id, png("b.png")).await.unwrap();
            assert_eq!(media.names(), ["a-1.png", "b.png"]);
            assert_eq!(
                media.versions().await,
                [
                    json!(["a-1.png", "a-1.png", "/api/media/file/a-1.png"]),
                    json!(["b.png", "b.png", "/api/media/file/b.png"]),
                ]
            );
            let args = DeleteById::new("media", id).override_access(true);
            media.cms.delete_by_id(args).await.unwrap();
            assert_eq!(media.names(), [""; 0]);
        },
    );
}
