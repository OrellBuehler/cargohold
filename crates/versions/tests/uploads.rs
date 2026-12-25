use std::{env, fs, path::PathBuf, time::Duration};

use cargohold::{
    Access, AccessArgs, Cms, Collection, CollectionVersions, Config, Create, Document, DocumentExt,
    File, FindVersionById, FindVersions, Id, LocalApi, Memory, RestoreVersion, Select, UpdateById,
    Upload, User, Value, document, field, json, start, text,
};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x02\x08\x06\0\0\0";

struct Media {
    cms: Cms,
    directory: PathBuf,
}

impl Media {
    async fn start(name: &str, change: impl FnOnce(Collection) -> Collection) -> Self {
        let directory = env::temp_dir().join(format!("versions_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        let media = Collection::new("media")
            .versions(true)
            .upload(Upload::new().static_dir(directory.to_str().unwrap()))
            .field(text("title"));
        let config = Config::new("secret", Memory)
            .collection(Collection::new("users").auth(true))
            .collection(change(media));
        let cms = start(config).await.unwrap();
        Self { cms, directory }
    }

    fn contents(&self) -> Vec<u8> {
        let files = fs::read_dir(&self.directory).unwrap();
        let mut contents: Vec<u8> = files
            .map(|file| *fs::read(file.unwrap().path()).unwrap().last().unwrap())
            .collect();
        contents.sort();
        contents
    }

    fn content(&self, doc: &Document) -> u8 {
        let path = self.directory.join(doc.text("filename").unwrap());
        *fs::read(path).unwrap().last().unwrap()
    }

    async fn create(&self, content: u8) -> Id {
        let args =
            Create::new("media", document! { "title": content.to_string() }).file(png(content));
        let doc = self.cms.create(args.override_access(true)).await.unwrap();
        doc.id().unwrap()
    }

    async fn update(&self, id: &Id, content: u8) {
        tokio::time::sleep(Duration::from_millis(2)).await;
        let args = UpdateById::new(
            "media",
            id.clone(),
            document! { "title": content.to_string() },
        );
        let args = args.file(png(content)).override_access(true);
        self.cms.update_by_id(args).await.unwrap();
    }

    async fn versions(&self) -> Vec<Document> {
        let args = FindVersions::new("media").sort(["updatedAt"]);
        let found = self.cms.find_versions(args.override_access(true)).await;
        found.unwrap().docs
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn png(content: u8) -> File {
    let data = [PNG, &[content]].concat();
    File {
        name: "a.png".into(),
        mimetype: "image/png".into(),
        size: data.len() as u64,
        data: data.into(),
        ..File::default()
    }
}

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

fn content(version: &Document) -> &Document {
    version.get("version").and_then(Value::as_object).unwrap()
}

#[test]
fn a_restored_version_gets_its_file_back() {
    run(async {
        let media = Media::start("restored", |media| media).await;
        let id = media.create(1).await;
        media.update(&id, 2).await;

        let versions = media.versions().await;
        let first = &versions[0];
        assert_eq!(media.content(content(first)), 1);
        assert_eq!(media.content(content(&versions[1])), 2);
        let version = first.id().unwrap();
        let name = content(first).text("filename").unwrap();
        let url = format!("/api/media/file/{name}?version={version}");
        assert_eq!(content(first).text("url"), Some(url.as_str()));
        let original = first.at("version.original.url").and_then(Value::as_str);
        assert_eq!(original, Some(url.as_str()));

        tokio::time::sleep(Duration::from_millis(2)).await;
        let restore = RestoreVersion::new("media", version).override_access(true);
        let restored = media.cms.restore_version(restore).await.unwrap();
        assert_eq!(restored.text("title"), Some("1"));
        assert_eq!(media.content(&restored), 1);
        assert_ne!(restored.text("filename"), Some(name));
        assert_eq!(
            restored.text("url"),
            restored.at("original.url").and_then(Value::as_str)
        );

        let versions = media.versions().await;
        let contents: Vec<_> = versions
            .iter()
            .map(|version| media.content(content(version)))
            .collect();
        assert_eq!(contents, [1, 2, 1]);
        assert_eq!(media.contents(), [1, 1, 2]);
    });
}

#[test]
fn files_of_deleted_versions_are_removed() {
    run(async {
        let limited = CollectionVersions::new().max_per_doc(2);
        let media = Media::start("limited", |media| media.versions(limited)).await;
        let id = media.create(1).await;
        for content in 2..=4 {
            media.update(&id, content).await;
        }
        assert_eq!(media.versions().await.len(), 2);
        assert_eq!(media.contents(), [3, 4]);
    });
}

#[test]
fn versions_need_access_to_their_file() {
    run(async {
        let media = Media::start("access", |media| {
            media.read_access(|args: AccessArgs| match args.is_reading_static_file {
                true => field("title").equals("1").into(),
                false => Access::Allow,
            })
        })
        .await;
        let id = media.create(1).await;
        let version = media.versions().await[0].id().unwrap();
        let user = User::new("users", document! { "id": 1 });
        let find = |select: Select| {
            let args = FindVersions::new("media").select(select).user(user.clone());
            media.cms.find_versions(args.override_access(false))
        };
        let find_one = || {
            let args = FindVersionById::new("media", version.clone()).user(user.clone());
            media.cms.find_version_by_id(args.override_access(false))
        };
        let title: Select =
            serde_json::from_value(json!({ "version": { "title": true } })).unwrap();
        let found = find(title.clone()).await.unwrap().docs;
        assert_eq!(found[0].at("version.title"), Some(&"1".into()));
        assert_eq!(found[0].get("parent"), None);
        assert!(find_one().await.is_ok());

        media.update(&id, 2).await;
        assert_eq!(find(title).await.unwrap_err().status, 403);
        assert_eq!(find_one().await.unwrap_err().status, 403);
    });
}
