use std::collections::{HashMap, HashSet};

use bytes::Bytes;
use cargohold_contracts::{
    Document, DocumentExt, File, FileContent, FileRole, FileToSave, Id, ImageNameArgs, ImageSize,
    ProviderOriginal, Req, Result, SanitizedCollection, Upload, Value, db, document, field,
};

use crate::{
    cleanup::db_context,
    content::{Content, blocking, is_complete, temp_path},
    detect::{FileType, detect},
    edits::{Point, set_focal_point},
    local::{directory, path_in},
    names::{can_resize, extension, extension_of_type, is_image, next_name, parts, safe_name},
    plan::Planner,
    probe::{Dimensions, dimensions},
    received::provider_reference,
    run::{Transformed, VariantResult},
    serve::with_filename,
    sessions::is_reserved,
    signed::uuid,
    stored::{api_path, file_url, is_built_on_request, is_managed},
    svg::inspect,
    variants::{hook_owners, owners},
};

pub struct Storage {
    pub can_store_original: bool,
    pub is_managed: bool,
    pub provider_original: Option<ProviderOriginal>,
    pub stages_files: bool,
}

impl Storage {
    pub fn of(upload: &Upload, file: Option<&File>) -> Self {
        let is_managed = upload.file_store.is_some();
        let is_at_provider = file.is_some_and(|file| provider_reference(file).is_some());
        let provider_original = file.and_then(|file| file.provider_original.clone());
        let provider_original = provider_original.filter(|_| upload.adapter.is_some());
        let stages_files = is_managed && !is_at_provider;
        Self {
            can_store_original: !upload.disable_local_storage
                || stages_files
                || provider_original.is_some(),
            is_managed,
            provider_original,
            stages_files,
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
    pub storage: Storage,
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
    identity: Document,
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
    pub async fn is_taken(&self, name: &str, checks_folder: bool) -> Result<bool> {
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
            while self.is_taken(&name, checks_folder).await?
                || is_reserved(self.req, &self.collection.slug, &name).await?
            {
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

fn object_key_of(key: Option<String>) -> Document {
    Document::from_iter(key.map(|key| ("_objectKey".to_owned(), Value::from(key))))
}

fn prefix_of(original: &ProviderOriginal) -> Document {
    let prefix = original.prefix.clone();
    Document::from_iter(prefix.map(|prefix| ("prefix".to_owned(), Value::from(prefix))))
}

fn identity_of(original: &ProviderOriginal) -> Document {
    let mut identity = object_key_of(original.object_key.clone());
    identity.extend(prefix_of(original));
    identity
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
        let Storage {
            can_store_original,
            is_managed: has_file_store,
            stages_files,
            ..
        } = self.storage;
        let provider_original = self.storage.provider_original.take();
        let own_id = self.planner.document_id.clone();
        let own_id = own_id
            .filter(|_| has_file_store)
            .and_then(|id| Id::from_value(&id));
        let names = Names {
            collection,
            own_id: own_id.as_ref(),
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
            None if !self.overwrites || is_local || stages_files && self.retained.is_some() => {
                names.free(described.name, true, |_| true).await?
            }
            None => described.name,
        };
        data.insert("filename".into(), filename.as_str().into());
        let has_generated = bytes.is_some() || variants.iter().any(|one| one.file.is_some());
        let object_key = match has_file_store
            && (stages_files || provider_original.is_some() && has_generated)
        {
            true => Some(uuid()?),
            false => None,
        };
        let provider_main = provider_original.as_ref().filter(|_| bytes.is_none());
        match (reused, provider_main) {
            (Some(original), _) => {
                data.extend(copy(original, &["_objectKey", "prefix", "url"]));
            }
            (None, Some(original)) => data.extend(identity_of(original)),
            (None, None) => data.extend(object_key_of(object_key.clone())),
        }

        let mut files = Vec::new();
        if can_store_original {
            let original = match (self.retained, &provider_original) {
                (Some(original), _) => original.clone(),
                (None, Some(original)) => {
                    let details = self.describe_original(&original.filename);
                    let mut details = details.await?;
                    details.extend(identity_of(original));
                    details
                }
                (None, None) => {
                    let is_other = |name: &str| object_key.is_some() || name != filename;
                    let (name, key) = match &bytes {
                        Some(_) => {
                            let name = safe_name(&self.file.name, None)?;
                            let name = names.free(name, true, is_other).await?;
                            let mut file =
                                FileToSave::new(name.as_str(), read_all(&self.file).await?);
                            file.role = Some(FileRole::Original);
                            files.push(file);
                            let key = object_key.as_ref().map(|_| uuid()).transpose()?;
                            (name, key)
                        }
                        None => (filename.clone(), object_key.clone()),
                    };
                    let mut details = self.describe_original(&name).await?;
                    details.extend(object_key_of(key));
                    details
                }
            };
            if provider_main.is_some() {
                data.extend(copy(&original, &["filename"]));
            }
            data.insert("original".into(), original.into());
        }

        let mut own_file = None;
        let mut save = |content: FileContent| {
            files.push(FileToSave {
                filename: filename.clone(),
                role: Some(match self.is_applied_at_request {
                    true => FileRole::Original,
                    false => FileRole::Default,
                }),
                content,
            });
        };
        if let Some(bytes) = bytes {
            save(FileContent::Bytes(bytes.clone()));
            own_file = Some(File {
                upload_reference: None,
                ..self.with_data(bytes)
            });
        } else if reused.is_none() && provider_main.is_none() {
            match temp_path(&self.file) {
                Some(path) if is_local || stages_files => save(FileContent::Path(path.into())),
                Some(_) => {}
                None if is_complete(&self.file) => {
                    let bytes = self.file.data.clone();
                    save(FileContent::Bytes(bytes.clone()));
                    own_file = Some(self.with_data(bytes));
                }
                None => {}
            }
        }

        let mut entries = Document::new();
        if !variants.is_empty() {
            let prefix = match &provider_original {
                Some(original) => prefix_of(original),
                None => copy(self.current, &["prefix"]),
            };
            let mut identity = object_key_of(object_key);
            identity.extend(prefix);
            let mut planned = Planned {
                identity,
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
        } else if is_managed(self.current) {
            let identity = ["_objectKey", "prefix", "url"];
            let details = ["filename", "filesize", "height", "mimeType", "width"];
            let names = identity.into_iter().chain(details);
            let none: Document = names.map(|name| (name.into(), Value::Null)).collect();
            data.insert("original".into(), none.into());
            data.insert("_objectKey".into(), Value::Null);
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
        let url = file_url(&api_path(&req.cms.config), &collection.slug, name, false);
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
        let Some(file) = variant.file else {
            if stored.is_some() {
                entry.extend(planned.identity.clone());
            }
            for name in ["filename", "filesize", "height", "mimeType", "url", "width"] {
                entry.insert(name.into(), Value::Null);
            }
            return Ok(entry);
        };
        entry.extend(planned.identity.clone());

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
        let is_local = !self.upload.disable_local_storage;
        let name = match is_local || self.storage.stages_files {
            true => names.free(name, is_local, can_use).await?,
            false => {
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
            files.push(FileToSave {
                filename: name,
                role: Some(FileRole::Variant(variant.name)),
                content: FileContent::Bytes(data),
            });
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
        let own_id = self.planner.document_id.as_ref().and_then(Id::from_value);
        let names = Names {
            own_id: own_id.as_ref(),
            ..*names
        };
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
