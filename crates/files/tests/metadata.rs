use std::{env, fs, io::Cursor, path::PathBuf, process};

use bytes::Bytes;
use cargohold::{
    AccessArgs, Body, Cms, Collection, Config, Create, Document, DocumentExt, Duplicate, Error,
    File, ImageSize, LocalApi, Login, Memory, Result, SharpCollection, Start, UpdateById, Upload,
    Value, document, handle, json, sharp_transformer, start_with,
};
use http::{Method, Request, StatusCode};
use image::{DynamicImage, ImageFormat, codecs::tiff::TiffEncoder};
use pictures::{corners, turned, turned_with};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

mod pictures;

const ALL: [&str; 4] = ["red", "green", "blue", "yellow"];
const JSON: &str = "application/json";
const DATE: &[u8] = b"whenwhen";
const FRAMES: &[u8] = b"the pictures and the sound of this video";
const SECRET: &[u8] = b"47.3769 N 8.5417 E";

struct Media {
    cms: Cms,
    directory: PathBuf,
    token: String,
}

impl Drop for Media {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

impl Media {
    async fn new(name: &str) -> Self {
        let directory = env::temp_dir().join(format!("metadata_{name}_{}", process::id()));
        let allow = |_: AccessArgs| true;
        let media = |slug: &str, removes: bool| {
            let upload = Upload::new()
                .remove_metadata(removes)
                .skip_safe_fetch(true)
                .static_dir(directory.join(slug).to_str().unwrap());
            Collection::new(slug)
                .upload(upload)
                .create_access(allow)
                .read_access(allow)
        };
        let mut config = Config::new("secret", Memory)
            .collection(media("clean", true))
            .collection(media("sized", true))
            .collection(media("kept", false))
            .collection(Collection::new("users").auth(true));
        let sizes = SharpCollection::new().variants([ImageSize::new("icon").width(30)]);
        let sharp = sharp_transformer().collection("sized", sizes);
        config.settings.upload.transformers.push(sharp.into());
        let temp = directory.join("temp").to_str().unwrap().to_owned();
        config.settings.upload.temp_file_dir = Some(temp);
        let cms = start_with(config, Start::Command).await.unwrap();
        let user = document! { "email": "a@example.com", "password": "test" };
        let create = Create::new("users", user.clone()).override_access(true);
        cms.create(create).await.unwrap();
        let login = cms.login(Login::new("users", user)).await.unwrap();
        Self {
            cms,
            directory,
            token: login.token.unwrap(),
        }
    }

    async fn create(&self, slug: &str, file: File) -> Result<Document> {
        let args = Create::new(slug, Document::new()).file(file);
        self.cms.create(args.override_access(true)).await
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        content_type: &str,
        body: impl Into<Bytes>,
    ) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", format!("JWT {}", self.token))
            .header("content-type", content_type);
        let request = request.body(Body::from(body.into())).unwrap();
        let (head, body) = handle(&self.cms, request).await.into_parts();
        let body = body.collect(usize::MAX).await.unwrap();
        (
            head.status,
            serde_json::from_slice(&body).unwrap_or_default(),
        )
    }

    fn files(&self, slug: &str) -> Vec<Vec<u8>> {
        let files = fs::read_dir(self.directory.join(slug)).unwrap();
        files
            .map(|file| fs::read(file.unwrap().path()).unwrap())
            .collect()
    }

    fn read(&self, slug: &str, doc: &Document) -> Vec<u8> {
        let name = doc.at("original.filename").and_then(Value::as_str);
        fs::read(self.directory.join(slug).join(name.unwrap())).unwrap()
    }
}

fn file(name: &str, mime_type: &str, data: impl Into<Bytes>) -> File {
    let data = data.into();
    File {
        name: name.into(),
        mimetype: mime_type.into(),
        size: data.len() as u64,
        data,
        ..File::default()
    }
}

async fn serve(photo: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let read = stream.read(&mut [0; 4096]).await.unwrap();
        assert_ne!(read, 0);
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n",
            photo.len()
        );
        let answer = [head.as_bytes(), &photo].concat();
        stream.write_all(&answer).await.unwrap();
    });
    format!("http://{address}/photo.jpg")
}

fn is_secret_in(data: &[u8]) -> bool {
    data.windows(SECRET.len()).any(|part| part == SECRET)
}

fn message(error: &Error) -> &str {
    let errors = error.data.as_ref().and_then(|data| data.get("errors"));
    let message = errors.and_then(|errors| errors[0]["message"].as_str());
    message.unwrap_or(&error.message)
}

fn exif(turn: u8) -> Vec<u8> {
    let length = SECRET.len() as u8;
    let mut exif = b"MM\0*\0\0\0\x08\0\x03".to_vec();
    exif.extend(b"\x01\x0f\0\x02\0\0\0");
    exif.extend([length, 0, 0, 0, 50]);
    exif.extend(b"\x01\x12\0\x03\0\0\0\x01\0");
    exif.extend([turn, 0, 0]);
    exif.extend(b"\x88\x25\0\x04\0\0\0\x01\0\0\0");
    exif.push(50 + length);
    exif.extend(b"\0\0\0\0");
    exif.extend(SECRET);
    exif.extend(b"\0\x01\0\x1d\0\x02\0\0\0\x0b\0\0\0\x08\0\0\0\0");
    exif
}

fn segment(marker: u8, name: &[u8]) -> Vec<u8> {
    let length = u16::try_from(2 + name.len() + SECRET.len()).unwrap();
    [&[0xff, marker], &length.to_be_bytes()[..], name, SECRET].concat()
}

fn jpeg(turn: u8) -> Vec<u8> {
    let photo = turned_with("jpg", turn, exif(turn));
    let mut data = photo[..2].to_vec();
    data.extend(segment(0xe1, b"http://ns.adobe.com/xap/1.0/\0"));
    data.extend(segment(0xe2, b"MPF\0"));
    data.extend(segment(0xed, b"Photoshop 3.0\0"));
    data.extend(segment(0xfe, b""));
    data.extend(&photo[2..]);
    data.extend(b"MotionPhoto_Data");
    data.extend(SECRET);
    data
}

fn png(turn: u8) -> Vec<u8> {
    let photo = turned_with("png", turn, exif(turn));
    let mut data = photo[..33].to_vec();
    for kind in [b"tEXt", b"iTXt", b"prVt"] {
        data.extend(u32::try_from(SECRET.len()).unwrap().to_be_bytes());
        data.extend(kind);
        data.extend(SECRET);
        data.extend(b"\0\0\0\0");
    }
    data.extend(&photo[33..]);
    data.extend(SECRET);
    data
}

fn webp(turn: u8) -> Vec<u8> {
    let mut data = turned_with("webp", turn, exif(turn)).to_vec();
    data[20] |= 1 << 2;
    data.extend(b"XMP ");
    data.extend(u32::try_from(SECRET.len()).unwrap().to_le_bytes());
    data.extend(SECRET);
    let size = u32::try_from(data.len() - 8).unwrap();
    data[4..8].copy_from_slice(&size.to_le_bytes());
    data.extend(SECRET);
    data
}

fn picture() -> DynamicImage {
    image::load_from_memory(&jpeg(1)).unwrap()
}

fn gif() -> Vec<u8> {
    let mut picture_data = Cursor::new(Vec::new());
    picture()
        .write_to(&mut picture_data, ImageFormat::Gif)
        .unwrap();
    let mut data = picture_data.into_inner();
    data.pop();
    for name in [&b"\xfe"[..], b"\xff\x0bXMP DataXMP"] {
        data.push(0x21);
        data.extend(name);
        data.push(SECRET.len() as u8);
        data.extend(SECRET);
        data.push(0);
    }
    data.push(0x3b);
    data
}

fn tiff() -> Vec<u8> {
    let mut data = Cursor::new(Vec::new());
    let encoder = TiffEncoder::new(&mut data);
    picture().to_rgb8().write_with_encoder(encoder).unwrap();
    let mut data = data.into_inner();
    let at = |data: &[u8], start: usize| {
        let bytes = data[start..start + 4].try_into().unwrap();
        u32::from_le_bytes(bytes) as usize
    };
    let start = at(&data, 4);
    let count = usize::from(data[start]);
    let entries = data[start + 2..start + 2 + count * 12].to_vec();
    let text = data.len();
    data.extend(SECRET);
    let position = data.len();
    let gps = position + 2 + (count + 2) * 12 + 4;
    data.extend([count as u8 + 2, 0]);
    data.extend(entries);
    data.extend(b"\x0f\x01\x02\0");
    data.extend(u32::try_from(SECRET.len()).unwrap().to_le_bytes());
    data.extend(u32::try_from(text).unwrap().to_le_bytes());
    data.extend(b"\x25\x88\x04\0\x01\0\0\0");
    data.extend(u32::try_from(gps).unwrap().to_le_bytes());
    data.extend(b"\0\0\0\0\x01\0\x1d\0\x02\0");
    data.extend(u32::try_from(SECRET.len()).unwrap().to_le_bytes());
    data.extend(u32::try_from(gps + 18).unwrap().to_le_bytes());
    data.extend(b"\0\0\0\0");
    data.extend(SECRET);
    data[4..8].copy_from_slice(&u32::try_from(position).unwrap().to_le_bytes());
    data
}

fn part(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let body = parts.concat();
    let size = u32::try_from(8 + body.len()).unwrap();
    [&size.to_be_bytes(), &kind[..], &body].concat()
}

fn heic(kinds: [&[u8; 4]; 3], picture: &[u8]) -> Vec<u8> {
    let head = part(b"ftyp", &[b"heic\0\0\0\0mif1heic"]);
    let exif = [b"\0\0\0\0", &exif(1)[..]].concat();
    let contents = [picture, &exif, SECRET];
    let meta = |first: usize| {
        let entries = kinds.iter().zip(1..).map(|(kind, id)| {
            let name: &[u8] = match *kind == b"mime" {
                true => b"\0application/rdf+xml\0",
                false => b"\0",
            };
            part(b"infe", &[&[2, 0, 0, 0, 0, id, 0, 0], *kind, name])
        });
        let entries = entries.collect::<Vec<_>>().concat();
        let mut places = b"\0\0\0\0\x44\0\0\x03".to_vec();
        let mut start = first;
        for (content, id) in contents.iter().zip(1..) {
            places.extend([0, id, 0, 0, 0, 1]);
            places.extend(u32::try_from(start).unwrap().to_be_bytes());
            places.extend(u32::try_from(content.len()).unwrap().to_be_bytes());
            start += content.len();
        }
        let list = part(b"iinf", &[b"\0\0\0\0\0\x03", &entries]);
        part(b"meta", &[&[0; 4], &list, &part(b"iloc", &[&places])])
    };
    let first = head.len() + meta(0).len() + 8;
    let id = part(b"uuid", &[&[7; 16], SECRET]);
    let motion = part(b"mpvd", &[SECRET]);
    [head, meta(first), part(b"mdat", &contents), id, motion].concat()
}

fn numbers(numbers: &[usize]) -> Vec<u8> {
    let numbers = numbers.iter().map(|number| u32::try_from(*number).unwrap());
    numbers.flat_map(u32::to_be_bytes).collect()
}

struct Movie {
    is_clean: bool,
}

impl Movie {
    fn text(&self, text: &[u8]) -> Vec<u8> {
        match self.is_clean {
            true => vec![0; text.len()],
            false => text.to_vec(),
        }
    }

    fn hidden(&self, kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        part(
            if self.is_clean { b"free" } else { kind },
            &[&self.text(body)],
        )
    }

    fn track(
        &self,
        id: usize,
        handler: &[u8; 4],
        tables: &[Vec<u8>],
        others: &[Vec<u8>],
    ) -> Vec<u8> {
        let head = [&[0; 4], &self.text(DATE)[..], &numbers(&[id]), b"turned"].concat();
        let kind = [&[0; 8], &handler[..], &[0; 12], &self.text(SECRET)].concat();
        let format = part(b"avc1", &[&[1; 42], &self.text(&[2; 32]), &[3; 9]]);
        let formats = part(b"stsd", &[&numbers(&[0, 1]), &format]);
        let samples = part(b"stbl", &[&formats, &tables.concat()]);
        let media = [
            part(b"mdhd", &[&[0; 4], &self.text(DATE), b"time"]),
            part(b"hdlr", &[&kind]),
            part(b"minf", &[&samples]),
        ];
        let media = part(b"mdia", &[&media.concat()]);
        [part(b"tkhd", &[&head]), media, others.concat()].concat()
    }

    fn file(&self) -> Vec<u8> {
        let head = [
            part(b"ftyp", &[b"mp42\0\0\0\0isommp42"]),
            self.hidden(b"uuid", &[&[7; 16], SECRET].concat()),
        ]
        .concat();
        let length = SECRET.len();
        let first = head.len() + 8 + FRAMES.len();
        let contents = [
            FRAMES,
            &self.text(SECRET),
            FRAMES,
            &self.text(&[SECRET, SECRET].concat()),
            FRAMES,
            &self.text(SECRET),
        ];
        let second = first + length + FRAMES.len();
        let third = second + 2 * length + FRAMES.len();
        let kept = [
            part(
                b"tref",
                &[
                    &part(b"tmcd", &[&numbers(&[1])]),
                    &self.hidden(b"cdsc", &numbers(&[9, 3])),
                ],
            ),
            part(
                b"uuid",
                &[
                    b"\xff\xcc\x82\x63\xf8\x55\x4a\x93\x88\x14\x58\x7a\x02\x52\x1f\xdd",
                    b"360",
                ],
            ),
            self.hidden(b"uuid", SECRET),
            self.hidden(b"udta", SECRET),
        ];
        let places = [
            part(b"stsz", &[&numbers(&[0, 0, 3, length, 9, length - 9])]),
            part(b"stsc", &[&numbers(&[0, 2, 1, 1, 1, 2, 2, 1])]),
            part(b"co64", &[&numbers(&[0, 2, 0, first, 0, second])]),
        ];
        let same_size = [
            part(b"stsz", &[&numbers(&[0, length, 2])]),
            part(b"stsc", &[&numbers(&[0, 1, 1, 1, 1])]),
            part(b"stco", &[&numbers(&[0, 2, second + length, third])]),
        ];
        let movie = [
            part(b"mvhd", &[&[0; 4], &self.text(DATE), b"rate"]),
            part(b"trak", &[&self.track(1, b"vide", &[], &kept)]),
            self.hidden(b"trak", &self.track(3, b"meta", &places, &[])),
            self.hidden(b"trak", &self.track(4, b"text", &same_size, &[])),
            self.hidden(b"meta", SECRET),
            self.hidden(b"udta", &part(b"\xa9xyz", &[SECRET])),
        ];
        [
            head,
            part(b"mdat", &contents),
            part(b"moov", &[&movie.concat()]),
            self.hidden(b"skip", SECRET),
        ]
        .concat()
    }
}

fn element(id: &[u8], body: &[u8]) -> Vec<u8> {
    [id, &[0x40, body.len() as u8], body].concat()
}

fn webm(is_clean: bool, track: u8) -> Vec<u8> {
    let movie = Movie { is_clean };
    let hidden = |id: &[u8], body: &[u8]| match is_clean {
        true => {
            let length = (id.len() + 2 + body.len() - 9) as u8;
            [
                &[0xec, 1, 0, 0, 0, 0, 0, 0, length][..],
                &vec![0; length.into()],
            ]
            .concat()
        }
        false => element(id, body),
    };
    let info = [
        element(b"\x2a\xd7\xb1", b"scale"),
        element(b"\x7b\xa9", &movie.text(SECRET)),
        element(b"\x44\x61", &movie.text(DATE)),
        element(b"\x57\x41", &movie.text(b"camera")),
    ];
    let track = [
        element(b"\x83", &[track]),
        element(b"\x53\x6e", &movie.text(SECRET)),
        element(b"\x86", b"V_VP9"),
    ];
    [
        element(b"\x1a\x45\xdf\xa3", b"\x42\x82\x84webm"),
        b"\x18\x53\x80\x67\x01\xff\xff\xff\xff\xff\xff\xff".to_vec(),
        element(b"\x15\x49\xa9\x66", &info.concat()),
        element(b"\x16\x54\xae\x6b", &element(b"\xae", &track.concat())),
        hidden(b"\x12\x54\xc3\x67", SECRET),
        b"\x1f\x43\xb6\x75\xff".to_vec(),
        element(b"\xa3", FRAMES),
        hidden(b"\x19\x41\xa4\x69", SECRET),
        hidden(b"\xec", SECRET),
    ]
    .concat()
}

#[tokio::test]
async fn photos_are_stored_without_metadata() {
    let media = Media::new("formats").await;
    for (extension, mime_type, make) in [
        ("jpg", "image/jpeg", jpeg as fn(u8) -> Vec<u8>),
        ("png", "image/png", png),
        ("webp", "image/webp", webp),
    ] {
        for turn in 1..=8 {
            let name = format!("{turn}.{extension}");
            let data = make(turn);
            assert!(is_secret_in(&data));
            let photo = image::load_from_memory(&data).unwrap();
            let doc = media.create("clean", file(&name, mime_type, data));
            let doc = doc.await.unwrap();
            let stored = media.read("clean", &doc);
            let size = doc.at("original.filesize");
            assert_eq!(size, Some(&stored.len().into()), "{name}");
            assert!(image::load_from_memory(&stored).unwrap() == photo, "{name}");

            let doc = media.create("sized", file(&name, mime_type, stored));
            let doc = doc.await.unwrap();
            let icon = doc.at("variants.icon.filename").and_then(Value::as_str);
            let icon = fs::read(media.directory.join("sized").join(icon.unwrap())).unwrap();
            assert_eq!(corners(&icon), ALL, "{name}");
        }
    }
    for (name, mime_type, data) in [
        ("a.gif", "image/gif", gif()),
        ("a.tiff", "image/tiff", tiff()),
    ] {
        assert!(is_secret_in(&data));
        let photo = image::load_from_memory(&data).unwrap();
        let doc = media.create("clean", file(name, mime_type, data));
        let stored = media.read("clean", &doc.await.unwrap());
        assert!(image::load_from_memory(&stored).unwrap() == photo, "{name}");
    }
    assert!(!media.files("clean").iter().any(|data| is_secret_in(data)));
}

#[tokio::test]
async fn photos_of_phones_keep_their_picture() {
    let media = Media::new("phones").await;
    let picture = b"the picture of this photo";
    let data = heic([b"hvc1", b"Exif", b"mime"], picture);
    let place = data.len();
    let doc = media.create("clean", file("a.heic", "image/heic", data.clone()));
    let stored = media.read("clean", &doc.await.unwrap());
    assert_eq!(stored.len(), place);
    assert!(!is_secret_in(&stored));
    assert!(stored.windows(picture.len()).any(|part| part == picture));
    let changed = data.iter().zip(&stored).position(|(a, b)| a != b).unwrap();
    assert!(data[..changed].ends_with(&[&picture[..], b"\0\0\0\0"].concat()));

    let mut data = data;
    data[8..12].copy_from_slice(b"miaf");
    let doc = media.create("clean", file("b.heif", "application/octet-stream", data));
    assert!(!is_secret_in(&media.read("clean", &doc.await.unwrap())));

    let unknown = heic([b"hvc1", b"Exif", b"new!"], picture);
    let small = [
        part(b"ftyp", &[b"mif3\0\0\0\0heic"]),
        part(b"mini", &[SECRET]),
    ]
    .concat();
    for data in [unknown, small] {
        let refused = media.create("clean", file("c.heic", "image/heic", data));
        let refused = refused.await.unwrap_err();
        assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn other_files_and_other_collections_stay_as_they_are() {
    let media = Media::new("others").await;
    let doc = media.create("kept", file("a.jpg", "image/jpeg", jpeg(6)));
    assert_eq!(media.read("kept", &doc.await.unwrap()), jpeg(6));

    let text = [b"%PDF-1.4 ", SECRET].concat();
    let doc = media.create("clean", file("a.pdf", "application/pdf", text.clone()));
    assert_eq!(media.read("clean", &doc.await.unwrap()), text);
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>"#;
    let doc = media.create("clean", file("a.svg", "image/svg+xml", &svg[..]));
    assert_eq!(media.read("clean", &doc.await.unwrap()), svg);

    for (name, mime_type, data) in [
        (
            "a.psd",
            "image/vnd.adobe.photoshop",
            &b"8BPS\0\x01 layers"[..],
        ),
        ("a.jpg", "image/jpeg", b"\xff\xd8\xff\xe0\0\x04ab"),
        ("b.jpg", "image/jpeg", b"no picture"),
        ("a.png", "image/png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"),
        ("a.gif", "image/gif", b"GIF89a\x01\0\x01\0\0\0\0\x99"),
        ("a.webp", "image/webp", b"RIFF\x04\0\0\0WEBP"),
    ] {
        let refused = media.create("clean", file(name, mime_type, data)).await;
        let error = refused.expect_err(name);
        assert_eq!(error.status, StatusCode::BAD_REQUEST, "{name}");
        assert_eq!(
            message(&error),
            "The metadata of this image cannot be removed.",
            "{name}"
        );
    }
}

#[tokio::test]
async fn every_way_of_uploading_removes_metadata() {
    let media = Media::new("ways").await;
    fs::create_dir_all(media.directory.join("clean")).unwrap();
    let path = media.directory.join("on-disk.jpg");
    fs::write(&path, jpeg(6)).unwrap();
    let mut on_disk = file("disk.jpg", "image/jpeg", Bytes::new());
    on_disk.size = jpeg(6).len() as u64;
    on_disk.temp_file_path = Some(path);
    let doc = media.create("clean", on_disk).await.unwrap();
    assert!(!is_secret_in(&media.read("clean", &doc)));

    let update = UpdateById::new("clean", doc.id().unwrap(), Document::new())
        .file(file("new.jpg", "image/jpeg", jpeg(3)))
        .override_access(true);
    let doc = media.cms.update_by_id(update).await.unwrap();
    assert_eq!(doc["filename"], "new.jpg");
    assert!(!media.files("clean").iter().any(|data| is_secret_in(data)));

    let name = doc.text("filename").unwrap();
    fs::write(media.directory.join("clean").join(name), jpeg(3)).unwrap();
    let duplicate = Duplicate::new("clean", doc.id().unwrap()).override_access(true);
    let copy = media.cms.duplicate(duplicate).await.unwrap();
    assert_ne!(copy["filename"], doc["filename"]);
    assert!(!is_secret_in(&media.read("clean", &copy)));

    let part = "--b\r\ncontent-disposition: form-data; name=\"file\"; filename=\"form.jpg\"\r\n\
                content-type: image/jpeg\r\n\r\n";
    let body = [part.as_bytes(), &jpeg(8), b"\r\n--b--\r\n"].concat();
    let form = "multipart/form-data; boundary=b";
    let (status, doc) = media.send(Method::POST, "/api/clean", form, body).await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(!is_secret_in(
        &media.read("clean", doc["doc"].as_object().unwrap())
    ));

    let data = json!({ "filename": "url.jpg", "url": serve(jpeg(5)).await });
    let (status, doc) = media
        .send(Method::POST, "/api/clean", JSON, data.to_string())
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(!is_secret_in(
        &media.read("clean", doc["doc"].as_object().unwrap())
    ));
}

#[tokio::test]
async fn an_upload_in_two_steps_removes_metadata() {
    let media = Media::new("steps").await;
    let upload = json!({
        "collectionSlug": "clean",
        "filename": "steps.jpg",
        "filesize": jpeg(6).len(),
        "mimeType": "image/jpeg",
    });
    let path = "/api/upload-instructions";
    let (_, instructions) = media
        .send(Method::POST, path, JSON, upload.to_string())
        .await;
    let url = instructions["request"]["url"].as_str().unwrap();
    let (status, _) = media.send(Method::PUT, url, "image/jpeg", jpeg(6)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let part = "--b\r\ncontent-disposition: form-data; name=";
    let file = &instructions["file"];
    let body =
        format!("{part}\"_payload\"\r\n\r\n{{}}\r\n{part}\"file\"\r\n\r\n{file}\r\n--b--\r\n");
    let form = "multipart/form-data; boundary=b";
    let (status, doc) = media.send(Method::POST, "/api/clean", form, body).await;
    assert_eq!(status, StatusCode::CREATED, "{doc}");
    let stored = media.read("clean", doc["doc"].as_object().unwrap());
    assert!(!is_secret_in(&stored));
    assert_eq!(doc["doc"]["original"]["filesize"], stored.len());
}

#[tokio::test]
async fn a_photo_without_metadata_stays_the_same() {
    let media = Media::new("same").await;
    for (extension, mime_type) in [
        ("jpg", "image/jpeg"),
        ("png", "image/png"),
        ("webp", "image/webp"),
    ] {
        let photo = turned(extension, 6);
        let name = format!("a.{extension}");
        let doc = media.create("clean", file(&name, mime_type, photo.clone()));
        assert!(media.read("clean", &doc.await.unwrap()) == photo, "{name}");
    }
}

#[tokio::test]
async fn videos_are_stored_without_metadata() {
    let media = Media::new("videos").await;
    let video = Movie { is_clean: false }.file();
    let clean = Movie { is_clean: true }.file();
    for (name, mime_type, video, clean) in [
        ("a.mp4", "video/mp4", video, clean),
        ("a.webm", "video/webm", webm(false, 1), webm(true, 1)),
    ] {
        assert!(is_secret_in(&video));
        assert!(!is_secret_in(&clean));
        let doc = media.create("clean", file(name, mime_type, video.clone()));
        assert!(media.read("clean", &doc.await.unwrap()) == clean, "{name}");
        let doc = media.create("clean", file(name, mime_type, clean.clone()));
        assert!(media.read("clean", &doc.await.unwrap()) == clean, "{name}");

        let path = media.directory.join(name);
        fs::write(&path, &video).unwrap();
        let mut on_disk = file(name, mime_type, Bytes::new());
        on_disk.size = video.len() as u64;
        on_disk.temp_file_path = Some(path.clone());
        let doc = media.create("clean", on_disk).await.unwrap();
        assert!(media.read("clean", &doc) == clean, "{name}");
        assert!(fs::read(path).unwrap() == video, "{name}");
        assert_eq!(
            fs::read_dir(media.directory.join("temp")).unwrap().count(),
            0
        );
    }
}

#[tokio::test]
async fn videos_that_cannot_be_cleaned_are_refused() {
    let media = Media::new("refused").await;
    let video = Movie { is_clean: false }.file();
    let clean = Movie { is_clean: true }.file();
    let fragment = part(b"moof", &[b"fragment"]);
    let list = part(b"moov", &[&part(b"gps ", &[SECRET])]);
    let doc = media.create(
        "clean",
        file("a.mp4", "video/mp4", [&clean[..], &fragment].concat()),
    );
    doc.await.unwrap();
    for (name, mime_type, data) in [
        (
            "fragments.mp4",
            "video/mp4",
            [&video[..], &fragment].concat(),
        ),
        ("dashcam.mp4", "video/mp4", [&clean[..], &list].concat()),
        ("subtitles.webm", "video/webm", webm(false, 17)),
        (
            "a.avi",
            "video/x-msvideo",
            b"RIFF\x04\0\0\0AVI LIST".to_vec(),
        ),
        ("a.mpg", "video/mpeg", b"\0\0\x01\xba\x44\0".to_vec()),
    ] {
        let refused = media.create("clean", file(name, mime_type, data)).await;
        let error = refused.expect_err(name);
        assert_eq!(error.status, StatusCode::BAD_REQUEST, "{name}");
        assert_eq!(
            message(&error),
            "The metadata of this video cannot be removed.",
            "{name}"
        );
    }
}
