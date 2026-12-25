use std::collections::{HashMap, HashSet};

use bytes::Bytes;
use cargohold_contracts::{
    Document, DocumentExt, File, Id, ImageNameArgs, ImageSize, Req, Result, SanitizedCollection,
    Upload, Value, db, document, field,
};

use crate::{
    cleanup::db_context,
    content::{Content, blocking, is_complete, temp_path},
    detect::{FileType, detect},
    edits::{Point, set_focal_point},
    local::{Source, directory, path_in},
    names::{can_resize, extension, extension_of_type, is_image, next_name, parts, safe_name},
    plan::Planner,
    probe::{Dimensions, dimensions},
    run::{Transformed, VariantResult},
    serve::with_filename,
    stored::{file_url, is_built_on_request},
    svg::inspect,
    variants::{hook_owners, owners},
};

#[derive(Clone, Debug)]
pub struct FileToSave {
    pub(crate) name: String,
    pub(crate) source: Source,
}

impl FileToSave {
    pub fn new(name: impl Into<String>, data: impl Into<Bytes>) -> Self {
        Self {
            name: name.into(),
            source: Source::Bytes(data.into()),
        }
    }
}

pub struct Output<'a> {
    pub current: &'a Document,
    pub file: File,
    pub focal_point: Option<Point>,
    pub has_focal_point_change: bool,
    pub is_applied_at_request: bool,
    pub is_resetting_crop: bool,
    pub kept_variants: Vec<String>,
    pub overwrites: bool,
    pub planner: Planner<'a>,
    pub prefix: Option<String>,
    pub retained: Option<&'a Document>,
    pub transformed: Option<Transformed>,
    pub transforms: &'a Value,
    pub upload: &'a Upload,
}

pub struct Built {
    pub data: Document,
    pub file: Option<File>,
    pub files: Vec<FileToSave>,
}

struct Description {
    mime_type: String,
    name: String,
    size: Option<Dimensions>,
}

struct Planned {
    names: HashSet<String>,
    variants: HashMap<String, Bytes>,
}

pub struct Names<'a> {
    pub collection: &'a SanitizedCollection,
    pub own_id: Option<&'a Id>,
    pub prefix: Option<&'a str>,
    pub req: &'a Req,
    pub upload: &'a Upload,
}

impl Names<'_> {
    async fn is_taken(&self, name: &str, checks_folder: bool) -> Result<bool> {
        let mut filter = with_filename(self.collection, name);
        let mut fields = self.collection.fields.iter();
        if let Some(prefix) = self.prefix
            && fields.any(|field| field.name.as_deref() == Some("prefix"))
        {
            filter = filter.and(field("prefix").equals(prefix));
        }
        if let Some(id) = self.own_id {
            filter = filter.and(field("id").not_equals(id.clone()));
        }
        let find = db::FindOne {
            filter,
            ..db::FindOne::new(self.collection.slug.as_str())
        };
        let db = &self.req.cms.db;
        if db.find_one(&db_context(self.req), find).await?.is_some() {
            return Ok(true);
        }
        if !checks_folder {
            return Ok(false);
        }
        let path = path_in(&directory(self.upload)?, name)?;
        Ok(tokio::fs::try_exists(path).await?)
    }

    pub async fn free(
        &self,
        mut name: String,
        checks_folder: bool,
        can_use: impl Fn(&str) -> bool,
    ) -> Result<String> {
        loop {
            while self.is_taken(&name, checks_folder).await? {
                name = next_name(&name);
            }
            if can_use(&name) {
                return Ok(name);
            }
            name = next_name(&name);
        }
    }

    pub async fn variants_at_request(
        &self,
        filename: &str,
        original: &Document,
        mut planned: HashSet<String>,
        variants: &[&str],
    ) -> Result<Document> {
        let original_name = original.text("filename").unwrap_or_default();
        planned.extend([filename.into(), original_name.into()]);
        let stem = parts(filename).0;
        let extension = match extension(original_name) {
            "" => String::new(),
            extension => format!(".{extension}"),
        };
        let checks_folder = !self.upload.disable_local_storage;
        let mut entries = Document::new();
        for ImageSize { name: variant, .. } in &self.upload.variants {
            if !variants.contains(&variant.as_str()) {
                continue;
            }
            let name = format!("{stem}-{variant}{extension}");
            let is_unplanned = |name: &str| !planned.contains(name);
            let name = self.free(name, checks_folder, is_unplanned).await?;
            planned.insert(name.clone());
            let mut entry = document! {
                "_stored": false,
                "filename": name,
                "filesize": null,
                "height": null,
                "mimeType": null,
                "url": null,
                "width": null,
            };
            entry.extend(copy(original, &["prefix"]));
            entries.insert(variant.clone(), entry.into());
        }
        Ok(entries)
    }
}

async fn read_all(file: &File) -> Result<Bytes> {
    match temp_path(file).filter(|_| file.data.is_empty()) {
        Some(path) => Ok(tokio::fs::read(path).await?.into()),
        None => Ok(file.data.clone()),
    }
}

fn describe(file: &File, transformed: Option<(&File, &Bytes)>) -> Result<Description> {
    let content = match transformed {
        Some((_, data)) => data.clone().into(),
        None => Content::of(file)?,
    };
    let name = transformed.map(|(file, _)| file.name.as_str());
    let name = name.filter(|name| !name.is_empty()).unwrap_or(&file.name);
    let own_name = safe_name(name, None)?;
    let mut output_extension = Some(extension(&own_name)).filter(|own| !own.is_empty());
    let mut mime_type = file.mimetype.as_str();
    if let Some((transformed, _)) = transformed {
        match detect(&content)? {
            Some(FileType {
                extension,
                mime_type: detected,
            }) => {
                output_extension = Some(extension);
                mime_type = detected;
            }
            None if !transformed.mimetype.is_empty() => mime_type = &transformed.mimetype,
            None => {}
        }
    }
    if mime_type == "application/xml" && output_extension == Some("svg") {
        mime_type = "image/svg+xml";
    }
    let size = is_image(mime_type).then(|| dimensions(&content).ok()?);
    Ok(Description {
        mime_type: mime_type.into(),
        name: safe_name(name, output_extension)?,
        size: size.flatten(),
    })
}

fn set_size(doc: &mut Document, size: Option<Dimensions>) {
    if let Some(Dimensions { width, height }) = size {
        doc.insert("width".into(), width.into());
        doc.insert("height".into(), height.into());
    }
}

fn copy(from: &Document, names: &[&str]) -> Document {
    let values = names.iter().filter_map(|name| {
        let value = from.get(*name)?;
        Some(((*name).to_owned(), value.clone()))
    });
    values.collect()
}

pub fn built_at_request(original: &Document, transforms: &Value) -> Document {
    let side = |name: &str| {
        let own = transforms.get("crop").and_then(|crop| crop.get(name));
        own.or_else(|| original.get(name)).cloned()
    };
    let mut doc = document! {
        "_objectKey": null,
        "_stored": false,
        "filesize": null,
        "height": side("height"),
        "url": null,
        "width": side("width"),
    };
    doc.extend(copy(original, &["filename", "mimeType", "prefix"]));
    doc
}

impl Output<'_> {
    fn unmade_variants(&self, made: &[VariantResult]) -> Vec<VariantResult> {
        let transformers = self.planner.transformers();
        let mut hooks = hook_owners(self.upload, &self.file.mimetype, transformers);
        if hooks.next().is_none() {
            return Vec::new();
        }
        let names = self.upload.variants.iter().map(|variant| &variant.name);
        let is_made = |name: &&String| {
            self.kept_variants.contains(name) || made.iter().any(|made| made.name == **name)
        };
        let unmade = names.filter(|name| !is_made(name));
        unmade
            .map(|name| VariantResult {
                file: None,
                name: name.clone(),
                size: None,
            })
            .collect()
    }

    pub async fn build(mut self) -> Result<Built> {
        let Planner {
            collection, req, ..
        } = self.planner.clone();
        let upload = self.upload;
        let is_local = !upload.disable_local_storage;
        let prefix = self.prefix.clone();
        let names = Names {
            collection,
            own_id: None,
            prefix: prefix.as_deref(),
            req,
            upload,
        };
        let (main, owners_run, mut variants) = match self.transformed.take() {
            Some(transformed) => (transformed.main, transformed.owners, transformed.variants),
            None => (None, Vec::new(), Vec::new()),
        };
        let stored_variants = self.current.get("variants").and_then(Value::as_object);
        let kept: Document = self
            .kept_variants
            .iter()
            .filter_map(|name| {
                let entry = stored_variants?.get(name)?;
                entry.get("filename")?.as_str()?;
                Some((name.clone(), entry.clone()))
            })
            .collect();
        self.kept_variants.retain(|name| kept.contains_key(name));
        let was_built_on_request = is_built_on_request(self.current);
        let reused = self
            .retained
            .filter(|_| self.is_resetting_crop && main.is_none());

        let mut data = Document::new();
        let focal_point = self
            .focal_point
            .filter(|_| upload.focal_point != Some(false) && can_resize(&self.file.mimetype));
        if let Some(Point { x, y }) = focal_point {
            let side = |side: f64| if side.is_nan() { 50.0 } else { side };
            let point = Point {
                x: side(x),
                y: side(y),
            };
            set_focal_point(&mut data, point);
        }
        variants.extend(self.unmade_variants(&variants));
        if let Some(original) = reused
            && !self.has_focal_point_change
            && variants.is_empty()
        {
            let identity = ["_objectKey", "prefix", "url"];
            let details = ["filename", "filesize", "height", "mimeType", "width"];
            data = copy(original, &identity);
            data.extend(copy(original, &details));
            data.extend(copy(self.current, &["variants"]));
            data.insert("original".into(), original.clone().into());
            if was_built_on_request {
                data.insert("_stored".into(), Value::Null);
            }
            return Ok(Built {
                data,
                file: None,
                files: Vec::new(),
            });
        }

        let bytes = match &main {
            Some(main) => Some(read_all(main).await?),
            None => None,
        };
        let file = self.file.clone();
        let transformed = main.zip(bytes.clone());
        let described = blocking(move || {
            let transformed = transformed.as_ref().map(|(file, bytes)| (file, bytes));
            describe(&file, transformed)
        });
        let described = described.await?;
        let filesize = bytes
            .as_ref()
            .map_or(self.file.size, |bytes| bytes.len() as u64);
        data.insert("mimeType".into(), described.mime_type.as_str().into());
        data.insert("filesize".into(), filesize.into());
        set_size(&mut data, described.size);
        let filename = match reused.and_then(|original| original.text("filename")) {
            Some(name) => name.into(),
            None if !self.overwrites || is_local => {
                names.free(described.name, true, |_| true).await?
            }
            None => described.name,
        };
        data.insert("filename".into(), filename.as_str().into());
        if let Some(original) = reused {
            data.extend(copy(original, &["_objectKey", "prefix", "url"]));
        }

        let mut files = Vec::new();
        if is_local {
            let original = match self.retained {
                Some(original) => original.clone(),
                None => {
                    let is_other = |name: &str| name != filename;
                    let name = match &bytes {
                        Some(_) => {
                            let name = safe_name(&self.file.name, None)?;
                            let name = names.free(name, true, is_other).await?;
                            let data = read_all(&self.file).await?;
                            files.push(FileToSave::new(name.as_str(), data));
                            name
                        }
                        None => filename.clone(),
                    };
                    self.describe_original(&name).await?
                }
            };
            data.insert("original".into(), original.into());
        }

        let mut own_file = None;
        if let Some(bytes) = bytes {
            files.push(FileToSave::new(filename.as_str(), bytes.clone()));
            own_file = Some(self.with_data(bytes));
        } else if reused.is_none() {
            match temp_path(&self.file) {
                Some(path) if is_local => files.push(FileToSave {
                    name: filename.clone(),
                    source: Source::Path(path.into()),
                }),
                Some(_) => {}
                None if is_complete(&self.file) => {
                    let bytes = self.file.data.clone();
                    files.push(FileToSave::new(filename.as_str(), bytes.clone()));
                    own_file = Some(self.with_data(bytes));
                }
                None => {}
            }
        }

        let mut entries = Document::new();
        if !variants.is_empty() {
            let mut planned = Planned {
                names: kept.values().filter_map(filename_of).collect(),
                variants: HashMap::new(),
            };
            planned.names.insert(filename.clone());
            planned
                .names
                .extend(data.get("original").and_then(filename_of));
            for variant in variants {
                let name = variant.name.clone();
                let main_type = &described.mime_type;
                let entry = self.build_variant(
                    &names,
                    &filename,
                    main_type,
                    variant,
                    &mut planned,
                    &mut files,
                );
                entries.insert(name, entry.await?.into());
            }
        }
        entries.extend(kept);
        if !entries.is_empty() {
            data.insert("variants".into(), entries.into());
        }

        let original = data.get("original").and_then(Value::as_object).cloned();
        if let Some(original) = original.as_ref().filter(|_| self.is_applied_at_request) {
            data.extend(built_at_request(original, self.transforms));
        } else if was_built_on_request {
            data.insert("_stored".into(), Value::Null);
        }
        if let Some(original) = &original {
            self.add_variants_at_request(&names, original, &owners_run, &mut data)
                .await?;
        }
        Ok(Built {
            data,
            file: own_file,
            files,
        })
    }

    async fn describe_original(&self, name: &str) -> Result<Document> {
        let Planner {
            collection, req, ..
        } = &self.planner;
        let file = &self.file;
        let url = file_url(&req.cms.config.routes.api, &collection.slug, name, false);
        let mut original = document! {
            "filename": name, "filesize": file.size, "mimeType": file.mimetype, "url": url,
        };
        original.extend(copy(self.current, &["prefix"]));
        if is_image(&file.mimetype) {
            let file = file.clone();
            let size = blocking(move || Ok(dimensions(&Content::of(&file)?).ok().flatten()));
            set_size(&mut original, size.await?);
        }
        Ok(original)
    }

    fn with_data(&self, data: Bytes) -> File {
        File {
            size: data.len() as u64,
            data,
            temp_file_path: None,
            ..self.file.clone()
        }
    }

    async fn build_variant(
        &self,
        names: &Names<'_>,
        filename: &str,
        main_type: &str,
        variant: VariantResult,
        planned: &mut Planned,
        files: &mut Vec<FileToSave>,
    ) -> Result<Document> {
        let stored = self.current.get("variants");
        let stored = stored.and_then(|stored| stored.get(&variant.name)?.as_object());
        let mut entry = Document::new();
        if stored.is_some_and(is_built_on_request) {
            entry.insert("_stored".into(), Value::Null);
        }
        let prefix = copy(self.current, &["prefix"]);
        let Some(file) = variant.file else {
            if stored.is_some() {
                entry.extend(prefix);
            }
            for name in ["filename", "filesize", "height", "mimeType", "url", "width"] {
                entry.insert(name.into(), Value::Null);
            }
            return Ok(entry);
        };
        entry.extend(prefix);

        let data = read_all(&file).await?;
        let main_type = main_type.to_owned();
        let given = variant.size;
        let content = data.clone();
        let (file, detected, mime_type, size) = blocking(move || {
            let content = Content::from(content);
            let mut detected = detect(&content)?;
            let is_xml = detected.is_some_and(|found| found.mime_type == "application/xml");
            if is_xml && inspect(&content)?.is_svg {
                detected = Some(FileType {
                    extension: "svg",
                    mime_type: "image/svg+xml",
                });
            }
            let mime_type = match detected {
                Some(detected) => detected.mime_type.into(),
                None if file.mimetype.is_empty() => main_type,
                None => file.mimetype.clone(),
            };
            let size = match given {
                Some((width, height)) => Some(Dimensions {
                    width: width.into(),
                    height: height.into(),
                }),
                None if is_image(&mime_type) => dimensions(&content).ok().flatten(),
                None => None,
            };
            Ok((file, detected, mime_type, size))
        })
        .await?;
        let (stem, main_extension) = parts(filename);
        let own_name = safe_name(&file.name, None).unwrap_or_default();
        let detected = detected.map_or("", |detected| detected.extension);
        let extension = [
            detected,
            extension(&own_name),
            extension_of_type(&file.mimetype),
            main_extension,
        ]
        .into_iter()
        .find(|extension| !extension.is_empty())
        .unwrap_or_default();
        let mut configured = self.upload.variants.iter();
        let configured = configured.find(|one| one.name == variant.name);
        let generate = configured.and_then(|one| one.generate_image_name.as_ref());
        let name = match (size, generate) {
            (None, _) if extension.is_empty() => format!("{stem}-{}", variant.name),
            (None, _) => format!("{stem}-{}.{extension}", variant.name),
            (Some(Dimensions { width, height }), Some(generate)) => generate.call(ImageNameArgs {
                extension: extension.into(),
                height: u32::try_from(height).unwrap_or(u32::MAX),
                original_name: stem,
                size_name: variant.name.clone(),
                width: u32::try_from(width).unwrap_or(u32::MAX),
            }),
            (Some(Dimensions { width, height }), None) => {
                format!("{stem}-{width}x{height}.{extension}")
            }
        };
        let can_use =
            |name: &str| !planned.names.contains(name) || planned.variants.get(name) == Some(&data);
        let name = match self.upload.disable_local_storage {
            false => names.free(name, true, can_use).await?,
            true => {
                let mut name = name;
                while !can_use(&name) {
                    name = next_name(&name);
                }
                name
            }
        };
        entry.extend(document! {
            "filename": name,
            "filesize": data.len(),
            "height": size.map(|size| size.height),
            "mimeType": mime_type,
            "url": null,
            "width": size.map(|size| size.width),
        });
        planned.names.insert(name.clone());
        if !planned.variants.contains_key(&name) {
            planned.variants.insert(name.clone(), data.clone());
            files.push(FileToSave::new(name, data));
        }
        Ok(entry)
    }

    async fn add_variants_at_request(
        &self,
        names: &Names<'_>,
        original: &Document,
        owners_run: &[String],
        data: &mut Document,
    ) -> Result<()> {
        let mime_type = &self.file.mimetype;
        let mut at_request: Vec<&str> = Vec::new();
        for owner in owners(self.upload, mime_type) {
            let build = self.planner.can_build_at_request(
                mime_type,
                self.transforms,
                Some(owner.slug.as_str()),
            );
            if !owners_run.contains(&owner.slug) && build.await? {
                at_request.extend(owner.variant_names.iter().map(String::as_str));
            }
        }
        if at_request.is_empty() {
            return Ok(());
        }
        let mut entries = match data.shift_remove("variants") {
            Some(Value::Object(entries)) => entries,
            _ => Document::new(),
        };
        let stored = entries
            .iter()
            .filter(|(name, _)| !at_request.contains(&name.as_str()));
        let reserved = stored.filter_map(|(_, one)| filename_of(one)).collect();
        let filename = data.text("filename").unwrap_or_default();
        entries.extend(
            names
                .variants_at_request(filename, original, reserved, &at_request)
                .await?,
        );
        data.insert("variants".into(), entries.into());
        Ok(())
    }
}

pub fn filename_of(entry: &Value) -> Option<String> {
    Some(entry.get("filename")?.as_str()?.into())
}
