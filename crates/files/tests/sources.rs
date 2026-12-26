use std::{
    env, fs,
    path::PathBuf,
    process,
    sync::{Arc, Mutex},
};

use bytes::Bytes;
use cargohold::{
    AccessArgs, BeforeChangeArgs, Body, Cms, Collection, Config, Create, Document, DocumentExt,
    Error, ExternalHeadersArgs, File, ImageSize, LocalApi, Memory, Operation, SharpCollection,
    Start, Update, Upload, Value, document, field, handle, json, sharp_transformer, start_with,
};
use http::{HeaderMap, Request, StatusCode};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

struct Site {
    cms: Cms,
    directory: PathBuf,
    host: String,
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

impl Site {
    async fn new(name: &str, server: &str, change: impl FnOnce(Collection) -> Collection) -> Self {
        Self::trusting(name, server, &[], change).await
    }

    async fn trusting(
        name: &str,
        server: &str,
        trusted: &[String],
        change: impl FnOnce(Collection) -> Collection,
    ) -> Self {
        let directory = env::temp_dir().join(format!("sources_{name}_{}", process::id()));
        let upload = Upload::new()
            .static_dir(directory.to_str().unwrap())
            .skip_safe_fetch(true);
        let allow = |_: AccessArgs| true;
        let media = Collection::new("media")
            .upload(upload)
            .create_access(allow)
            .read_access(allow);
        let sizes = SharpCollection::new().variants([ImageSize::new("icon").width(4).height(4)]);
        let sharp = sharp_transformer().collection("media", sizes);
        let mut config = Config::new("secret", Memory)
            .collection(change(media))
            .server_url(server);
        config.settings.upload.transformers.push(sharp.into());
        config.settings.csrf = trusted.to_vec();
        let cms = start_with(config, Start::Command).await.unwrap();
        let host = "localhost:3000".into();
        Self {
            cms,
            directory,
            host,
        }
    }

    async fn read(&self, url: &str) -> (StatusCode, Value) {
        let data = json!({ "url": url, "filename": "image.png" });
        let request = Request::post("/api/media")
            .header("content-type", "application/json")
            .header("host", &self.host)
            .header("origin", format!("http://{}", self.host))
            .header("cookie", "other=1; payload-token=123")
            .body(Body::from(Bytes::from(data.to_string())));
        let response = handle(&self.cms, request.unwrap()).await;
        let (head, body) = response.into_parts();
        let body = body.collect(usize::MAX).await.unwrap();
        (head.status, serde_json::from_slice(&body).unwrap())
    }
}

type Seen = Arc<Mutex<Vec<(String, Option<String>)>>>;

async fn server() -> (u16, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Seen::default();
    let log = seen.clone();
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = vec![0; 4096];
            let length = stream.read(&mut request).await.unwrap();
            let request = String::from_utf8_lossy(&request[..length]).into_owned();
            let path = request.split(' ').nth(1).unwrap().to_owned();
            let cookie = request
                .lines()
                .find_map(|line| line.strip_prefix("cookie: "));
            log.lock()
                .unwrap()
                .push((path.clone(), cookie.map(str::to_owned)));
            let answer = match path.as_str() {
                "/away" => format!(
                    "HTTP/1.1 302 Found\r\nLocation: http://localhost:{port}/image.png\r\n\
                     Content-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .into_bytes(),
                _ => {
                    let image = png(8);
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\n\
                         Connection: close\r\n\r\n",
                        image.len()
                    );
                    [head.as_bytes(), &image].concat()
                }
            };
            stream.write_all(&answer).await.unwrap();
        }
    });
    (port, seen)
}

fn png(width: u32) -> Bytes {
    let mut data = std::io::Cursor::new(Vec::new());
    let image = image::RgbImage::new(width, width);
    image.write_to(&mut data, image::ImageFormat::Png).unwrap();
    data.into_inner().into()
}

fn file(name: &str, width: u32) -> File {
    let data = png(width);
    File {
        name: name.into(),
        mimetype: "image/png".into(),
        size: data.len() as u64,
        data,
        ..File::default()
    }
}

#[tokio::test]
async fn only_the_own_server_gets_cookies() {
    let (port, seen) = server().await;
    let own = format!("http://127.0.0.1:{port}");
    let other = format!("http://localhost:{port}");
    let site = Site::new("cookies", &own, |media| media).await;
    let call = |path: &str, cookie: Option<&str>| (path.to_owned(), cookie.map(str::to_owned));
    let cookies = Some("other=1; payload-token=123");
    for (url, calls) in [
        (
            "/image.png?size=large#part".into(),
            vec![call("/image.png?size=large", cookies)],
        ),
        (
            "assets/image.png".into(),
            vec![call("/assets/image.png", cookies)],
        ),
        (
            format!("//localhost:{port}/a.png"),
            vec![call("/a.png", None)],
        ),
        (
            format!("HTTP://LOCALHOST:{port}/a.png"),
            vec![call("/a.png", None)],
        ),
        (format!("{own}/a.png"), vec![call("/a.png", None)]),
        (format!("{other}/a.png"), vec![call("/a.png", None)]),
        (
            "/away".into(),
            vec![call("/away", cookies), call("/image.png", None)],
        ),
    ] {
        let (status, body) = site.read(&url).await;
        assert_eq!(status, StatusCode::CREATED, "{url} {body}");
        assert_eq!(std::mem::take(&mut *seen.lock().unwrap()), calls, "{url}");
    }
    for url in [
        "ftp://files.example.com/a.png",
        "data:text/plain,image",
        "http://[",
    ] {
        assert_eq!(site.read(url).await.0, StatusCode::BAD_REQUEST, "{url}");
    }
    assert_eq!(*seen.lock().unwrap(), []);
}

#[tokio::test]
async fn without_a_server_address_the_own_server_has_to_be_trusted() {
    let (port, seen) = server().await;
    let own = format!("127.0.0.1:{port}");
    for is_trusted in [false, true] {
        let trusted = is_trusted.then(|| format!("http://{own}"));
        let name = format!("trust_{is_trusted}");
        let mut site = Site::trusting(&name, "", trusted.as_slice(), |media| media).await;
        site.host = own.clone();
        assert_eq!(site.read("/image.png").await.0, StatusCode::CREATED);
        let seen = std::mem::take(&mut *seen.lock().unwrap());
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].1.is_some(), is_trusted);
    }
}

#[tokio::test]
async fn a_filter_decides_about_headers_for_each_server() {
    let (port, seen) = server().await;
    let own = format!("http://127.0.0.1:{port}");
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let filter = move |args: ExternalHeadersArgs| {
        log.lock().unwrap().push((args.url, args.is_same_origin));
        let cookie = args.headers.get("cookie").cloned();
        HeaderMap::from_iter(cookie.map(|cookie| (http::header::COOKIE, cookie)))
    };
    let change = |mut media: Collection| {
        let upload = media.upload.get().unwrap().clone();
        media.upload = upload.external_file_header_filter(filter).into();
        media
    };
    let site = Site::new("filter", &own, change).await;
    assert_eq!(site.read("/away").await.0, StatusCode::CREATED);
    let urls = [
        (format!("{own}/away"), true),
        (format!("http://localhost:{port}/image.png"), false),
    ];
    assert_eq!(*asked.lock().unwrap(), urls);
    let seen = seen.lock().unwrap();
    assert!(seen.iter().all(|(_, cookie)| cookie.is_some()) && seen.len() == 2);
}

#[tokio::test]
async fn a_name_with_a_hash_is_encoded_in_the_address() {
    let site = Site::new("hash", "", |media| media).await;
    let create = Create::new("media", Document::new()).file(file("file #hash.png", 8));
    let doc = site.cms.create(create.override_access(true)).await.unwrap();
    assert_eq!(doc.text("filename"), Some("file #hash.png"));
    let url = "/api/media/file/file%20%23hash.png";
    assert_eq!(doc.text("url"), Some(url));
    let request = Request::get(url).body(Body::Empty).unwrap();
    assert_eq!(handle(&site.cms, request).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn every_document_of_a_change_has_its_own_file() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let hook = move |args: BeforeChangeArgs| {
        if args.operation == Operation::Update {
            let file = args.req.file.as_ref().map(|file| file.name.clone());
            let before = args
                .original_doc
                .as_ref()
                .and_then(|doc| doc.text("filename"));
            log.lock().unwrap().push((file, before.map(str::to_owned)));
        }
        Ok::<_, Error>(None::<Document>)
    };
    let site = Site::new("own", "", |media| media.before_change(hook)).await;
    for (name, width) in [("a.png", 40), ("b.png", 60)] {
        let create = Create::new("media", Document::new()).file(file(name, width));
        site.cms.create(create.override_access(true)).await.unwrap();
    }
    let crop = json!({ "x": 0, "y": 0, "width": 20, "height": 20 });
    let data = document! { "_transforms": { "crop": crop, "focalPoint": { "x": 30, "y": 30 } } };
    let update = Update::new("media", data).filter(field("id").exists(true));
    let result = site.cms.update(update.override_access(true)).await.unwrap();
    assert_eq!((result.errors.len(), result.docs.len()), (0, 2));
    let mut seen = seen.lock().unwrap().clone();
    seen.sort();
    let names = ["a.png", "b.png"].map(|name| (Some(name.into()), Some(name.into())));
    assert_eq!(seen, names);
    for doc in result.docs {
        assert_eq!(doc.get("width"), Some(&20.into()));
        let original = doc.at("original.width").and_then(Value::as_i64);
        assert!([Some(40), Some(60)].contains(&original));
        assert_eq!(doc.at("variants.icon.width"), Some(&4.into()));
    }
}

#[tokio::test]
async fn a_file_on_the_disk_is_checked_like_one_in_memory() {
    let change = |mut media: Collection| {
        let upload = media.upload.get().unwrap().clone();
        media.upload = upload.mime_types(["image/*", "application/pdf"]).into();
        media
    };
    let site = Site::new("waiting", "", change).await;
    fs::create_dir_all(&site.directory).unwrap();
    let path = site.directory.join("waiting");
    let script = "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>";
    for (name, mime_type, data, is_allowed) in [
        ("a.png", "image/png", Some(png(8)), true),
        ("a.html", "text/html", Some("<html></html>".into()), false),
        ("a.svg", "image/svg+xml", Some(script.into()), false),
        ("a.pdf", "application/pdf", Some("no pdf".into()), false),
        ("b.png", "image/png", None, false),
    ] {
        let size = data.as_ref().map_or(9, Bytes::len) as u64;
        let _ = fs::remove_file(&path);
        if let Some(data) = data {
            fs::write(&path, data).unwrap();
        }
        let waiting = File {
            name: name.into(),
            mimetype: mime_type.into(),
            size,
            temp_file_path: Some(path.clone()),
            ..File::default()
        };
        let create = Create::new("media", Document::new()).file(waiting);
        let created = site.cms.create(create.override_access(true)).await;
        assert_eq!(created.is_ok(), is_allowed, "{name} {created:?}");
        assert_eq!(site.directory.join(name).exists(), is_allowed);
    }
}
