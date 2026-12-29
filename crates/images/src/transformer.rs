use std::{
    num::NonZero,
    sync::{Arc, LazyLock, Mutex, PoisonError},
    thread::available_parallelism,
};

use bytes::Bytes;
use cargohold_contracts::{
    CanTransformArgs, Config, Document, Error, File, FileSource, Function, ImageSize, IntoFunction,
    Marker, Req, Result, TransformFileArgs, TransformOperation, TransformPlan, TransformPurpose,
    TransformVariantArgs, TransformedFile, TransformedVariant, UploadTransformer, Value,
};
use cargohold_fields::js::is_truthy;
use cargohold_files::{is_built_at_request, register_upload_variants};
use indexmap::IndexMap;
use tokio::sync::{OnceCell, Semaphore};

use crate::{
    decode::format_of,
    dynamic::{Resizing, SharpDynamic, handle_request},
    options::{Format, Load, Output, Resize, Trim, invalid},
    sharp::{Encoded, Metadata, Region, Sharp},
    variant::{Action, action, extract_around, saved_focal_point},
};

const ANIMATED: [&str; 3] = ["image/avif", "image/gif", "image/webp"];
const MIME_TYPES: [&str; 6] = [
    "image/jpeg",
    "image/png",
    "image/gif",
    "image/webp",
    "image/tiff",
    "image/avif",
];

pub fn is_animated(mime_type: &str) -> bool {
    ANIMATED.contains(&mime_type)
}

pub async fn compute<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    static PERMITS: LazyLock<Semaphore> =
        LazyLock::new(|| Semaphore::new(available_parallelism().map_or(1, NonZero::get)));
    let permit = PERMITS.acquire().await.map_err(std::io::Error::other)?;
    let work = move || {
        let _permit = permit;
        work()
    };
    tokio::task::spawn_blocking(work).await?
}

#[derive(Clone, Debug)]
pub struct WithMetadataArgs {
    pub metadata: Metadata,
    pub req: Req,
}

#[derive(Clone, Debug, Default)]
pub enum WithMetadata {
    #[default]
    Never,
    Always,
    When(Function<WithMetadataArgs, bool>),
}

impl From<bool> for WithMetadata {
    fn from(keeps: bool) -> Self {
        match keeps {
            true => Self::Always,
            false => Self::Never,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SharpCollection {
    pub constructor_options: Option<Document>,
    pub crop: Option<bool>,
    pub focal_point: Option<bool>,
    pub format_options: Option<Document>,
    pub resize_after_crop: bool,
    pub resize_options: Option<Document>,
    pub trim_options: Option<Value>,
    pub variants: Vec<ImageSize>,
    pub with_metadata: WithMetadata,
}

impl SharpCollection {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn constructor_options(mut self, options: Document) -> Self {
        self.constructor_options = Some(options);
        self
    }

    pub fn crop(mut self, crop: bool) -> Self {
        self.crop = Some(crop);
        self
    }

    pub fn focal_point(mut self, focal_point: bool) -> Self {
        self.focal_point = Some(focal_point);
        self
    }

    pub fn format_options(mut self, options: Document) -> Self {
        self.format_options = Some(options);
        self
    }

    pub fn resize_after_crop(mut self, resizes: bool) -> Self {
        self.resize_after_crop = resizes;
        self
    }

    pub fn resize_options(mut self, options: Document) -> Self {
        self.resize_options = Some(options);
        self
    }

    pub fn trim_options(mut self, options: impl Into<Value>) -> Self {
        self.trim_options = Some(options.into());
        self
    }

    pub fn variants(mut self, variants: impl IntoIterator<Item = ImageSize>) -> Self {
        self.variants = variants.into_iter().collect();
        self
    }

    pub fn with_metadata(mut self, keeps: bool) -> Self {
        self.with_metadata = keeps.into();
        self
    }

    pub fn with_metadata_when<M>(
        mut self,
        keeps: impl IntoFunction<WithMetadataArgs, bool, M>,
    ) -> Self {
        self.with_metadata = WithMetadata::When(Function::new(keeps));
        self
    }

    fn trims(&self) -> bool {
        is_truthy(self.trim_options.as_ref())
    }

    fn adjusts(&self) -> bool {
        self.resize_options.is_some()
            || self.format_options.is_some()
            || self.trims()
            || self.constructor_options.is_some()
    }

    async fn encode(&self, sharp: Sharp, req: &Req) -> Result<Encoded> {
        let keeps = match &self.with_metadata {
            WithMetadata::Never => false,
            WithMetadata::Always => true,
            WithMetadata::When(keeps) => {
                let probed = sharp.clone();
                let metadata = compute(move || probed.metadata()).await?;
                let req = req.clone();
                keeps.call(WithMetadataArgs { metadata, req }).await?
            }
        };
        let sharp = match keeps {
            true => sharp.with_metadata(),
            false => sharp,
        };
        compute(move || sharp.encode()).await
    }
}

pub type SharpCollections = IndexMap<String, SharpCollection>;

#[derive(Clone, Debug)]
pub struct SharpTransformer {
    slug: String,
    collections: SharpCollections,
    dynamic: Option<SharpDynamic>,
}

pub fn sharp_transformer() -> SharpTransformer {
    SharpTransformer {
        slug: "sharp".into(),
        collections: SharpCollections::new(),
        dynamic: None,
    }
}

impl SharpTransformer {
    pub fn slug(mut self, slug: impl Into<String>) -> Self {
        self.slug = slug.into();
        self
    }

    pub fn collection(mut self, slug: impl Into<String>, collection: SharpCollection) -> Self {
        self.collections.insert(slug.into(), collection);
        self
    }

    pub fn dynamic(mut self, dynamic: impl Into<Option<SharpDynamic>>) -> Self {
        self.dynamic = dynamic.into();
        self
    }
}

#[derive(Debug, Default)]
struct Ownership {
    is_fallback: bool,
    listed: Vec<String>,
}

#[derive(Debug)]
struct Instance {
    options: SharpTransformer,
    marker: Marker,
    ownership: Mutex<Ownership>,
}

fn listed(transformer: &UploadTransformer) -> Option<&SharpCollections> {
    transformer.marker.as_ref()?.get()
}

impl From<SharpTransformer> for UploadTransformer {
    fn from(options: SharpTransformer) -> Self {
        let slug = options.slug.clone();
        let marker = Marker::new(options.collections.clone());
        let instance = Arc::new(Instance {
            ownership: Mutex::new(Ownership {
                is_fallback: true,
                listed: options.collections.keys().cloned().collect(),
            }),
            marker: marker.clone(),
            options,
        });
        let (init, can_transform, file, variant, request) = (
            instance.clone(),
            instance.clone(),
            instance.clone(),
            instance.clone(),
            instance,
        );
        Self::new(slug)
            .marker(marker)
            .mime_types(MIME_TYPES)
            .init(move |config| init.init(config))
            .can_transform(move |args| {
                let instance = can_transform.clone();
                async move { instance.can_transform(&args).await }
            })
            .transform_file(move |args| {
                let instance = file.clone();
                async move { instance.transform_file(args).await }
            })
            .transform_variant(move |args| {
                let instance = variant.clone();
                async move { instance.transform_variant(args).await }
            })
            .handle_request(move |args| {
                let dynamic = request.options.dynamic.clone().unwrap_or_default();
                handle_request(dynamic, args)
            })
    }
}

impl Instance {
    fn init(&self, config: Config) -> Result<Config> {
        let SharpTransformer {
            slug,
            collections,
            dynamic,
        } = &self.options;
        if let Some(only) = dynamic.as_ref().and_then(|one| one.collections.as_ref()) {
            check_dynamic(&config, only)?;
        }
        let is_own = |other: &UploadTransformer| {
            let marker = other.marker.as_ref();
            marker.is_some_and(|marker| marker.is_same(&self.marker))
        };
        let transformers = &config.settings.upload.transformers;
        for collection in collections.keys() {
            let owners = transformers.iter().filter(|other| {
                is_own(other) || listed(other).is_some_and(|listed| listed.contains_key(collection))
            });
            let owners: Vec<_> = owners.map(|owner| format!("\"{}\"", owner.slug)).collect();
            if owners.len() > 1 {
                return Err(Error::internal(format!(
                    "Invalid `sharpTransformer({{ collections }})` configuration: collection \
                     \"{collection}\" has upload settings on more than one Sharp transformer: {}. \
                     Configure each collection on exactly one instance.",
                    owners.join(", ")
                )));
            }
        }
        let mut instances = transformers.iter().filter(|other| listed(other).is_some());
        let listed = transformers.iter().filter_map(listed);
        *self
            .ownership
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Ownership {
            is_fallback: instances.next().is_some_and(is_own),
            listed: listed.flat_map(IndexMap::keys).cloned().collect(),
        };

        let keys = vec!["focalPoint".to_owned()];
        let variants = collections.iter().map(|(slug, collection)| {
            let variants = collection.variants.iter().cloned();
            let variants = variants.map(|variant| variant.uses_transform_keys(keys.clone()));
            (slug.as_str(), variants.collect())
        });
        let mut config = register_upload_variants(config, slug, variants)?;
        for collection in &mut config.collections {
            let Some(sharp) = collections.get(&collection.slug) else {
                continue;
            };
            let Some(mut upload) = collection.upload.get().cloned() else {
                continue;
            };
            upload.crop = sharp.crop.or(upload.crop);
            upload.focal_point = sharp.focal_point.or(upload.focal_point);
            let keeps_metadata = !matches!(sharp.with_metadata, WithMetadata::Never);
            upload.has_image_adjustments = Some(sharp.adjusts() || keeps_metadata);
            collection.upload = upload.into();
        }
        Ok(config)
    }

    fn owns(&self, collection: &str) -> bool {
        let ownership = self.ownership.lock();
        let ownership = ownership.unwrap_or_else(PoisonError::into_inner);
        self.options.collections.contains_key(collection)
            || ownership.is_fallback && !ownership.listed.iter().any(|slug| slug == collection)
    }

    async fn can_transform(&self, args: &CanTransformArgs) -> Result<TransformPlan> {
        let slug = &args.collection_slug;
        if args.operation == TransformOperation::Request {
            let Some(dynamic) = &self.options.dynamic else {
                return Ok(false.into());
            };
            let only = dynamic.collections.as_ref();
            let is_included = only.is_none_or(|only| only.contains(slug));
            let can_transform = args.purpose != Some(TransformPurpose::PersistedDefault)
                && is_included
                && Resizing::is_wanted(&args.req);
            return Ok(can_transform.into());
        }
        if args.variant_name.is_some() || !self.owns(slug) {
            return Ok(false.into());
        }
        let collection = self.options.collections.get(slug);
        if collection.is_none() && is_built_at_request(args).await? {
            return Ok(false.into());
        }
        let has_work = saved_crop(&args.doc).is_some()
            || is_animated(&args.mime_type)
            || collection.is_some_and(|one| one.adjusts() || !one.variants.is_empty());
        Ok(match has_work {
            true => TransformPlan {
                can_transform: true,
                handled_transform_keys: vec!["crop".into()],
                options: None,
            },
            false => false.into(),
        })
    }

    async fn transform_file(&self, args: TransformFileArgs) -> Result<TransformedFile> {
        let TransformFileArgs {
            req,
            collection_slug,
            doc,
            source,
            ..
        } = args;
        let default = SharpCollection::default();
        let collection = self.options.collections.get(&collection_slug);
        let collection = collection.unwrap_or(&default);
        let is_animated = is_animated(&source.mime_type);
        let to_file = |data: Bytes| TransformedFile {
            file: Some(File {
                mimetype: source.mime_type.clone(),
                name: source.filename.clone(),
                size: data.len() as u64,
                data,
                ..File::default()
            }),
            ..TransformedFile::default()
        };

        if let Some(crop) = saved_crop(&doc) {
            let opened = open(&source).await?;
            if let Some(size) = opened.shown_size() {
                let cropped = collection.crop_file(&req, &crop, &opened, size, is_animated);
                return Ok(match cropped.await? {
                    Some(data) => to_file(data),
                    None => TransformedFile::default(),
                });
            }
        }
        if !is_animated && !collection.adjusts() {
            return Ok(TransformedFile::default());
        }
        let opened = open(&source).await?;
        let output = collection.format_options.as_ref();
        let output = output.map(Output::from_document).transpose()?;
        let still = match is_animated {
            true => opened.still_format(output.as_ref()).await?,
            false => None,
        };
        let output = output.filter(|_| still != Some(Format::Avif));
        let is_animated = is_animated && matches!(still, None | Some(Format::Avif));
        let mut sharp = match &collection.constructor_options {
            Some(options) => {
                let mut load = Load::from_document(options)?;
                load.animated |= is_animated;
                Sharp::new(opened.data.clone(), load)
            }
            None => opened.sharp(is_animated),
        }
        .rotate();
        if let Some(options) = &collection.resize_options {
            sharp = sharp.resize(Resize::from_document(options)?);
        }
        if let Some(output) = output {
            sharp = sharp.to_format(output);
        }
        if let Some(options) = collection
            .trim_options
            .as_ref()
            .filter(|_| collection.trims())
        {
            sharp = sharp.trim(Trim::from_value(options)?);
        }
        Ok(to_file(collection.encode(sharp, &req).await?.data))
    }

    async fn transform_variant(
        &self,
        args: TransformVariantArgs,
    ) -> Result<Option<TransformedVariant>> {
        let TransformVariantArgs {
            req,
            collection_slug,
            doc,
            original_source: source,
            variant_name,
            ..
        } = args;
        let Some(collection) = self.options.collections.get(&collection_slug) else {
            return Ok(None);
        };
        let mut variants = collection.variants.iter();
        let Some(variant) = variants.find(|variant| variant.name == variant_name) else {
            return Ok(None);
        };
        let opened = open(&source).await?;
        let Some(size) = Sharp::upright_size_of(&opened.data) else {
            return Ok(None);
        };
        let Value::Object(mut options) = serde_json::to_value(variant)? else {
            return Ok(None);
        };
        if is_truthy(options.get("withoutReduction")) {
            for (name, default) in [("fit", "contain"), ("position", "left top")] {
                if !is_truthy(options.get(name)) {
                    options.insert(name.into(), default.into());
                }
            }
        }
        let own = req.cms.config.collection(&collection_slug);
        let own = own.and_then(|own| own.upload.get()?.focal_point);
        let has_focal_point = collection.focal_point.or(own) != Some(false);
        let focal_point = match action(&options, size, has_focal_point) {
            Action::Omit => return Ok(None),
            Action::Resize => None,
            Action::ResizeWithFocalPoint => saved_focal_point(&doc),
        };

        let output = variant.format_options.as_ref();
        let output = output.map(Output::from_document).transpose()?;
        let mut is_animated = is_animated(&source.mime_type);
        if is_animated && let Some(still) = opened.still_format(output.as_ref()).await? {
            if still == Format::Avif {
                return Ok(None);
            }
            is_animated = false;
        }
        let mut sharp = opened.sharp(is_animated).rotate();
        sharp = match focal_point {
            Some(point) => compute(move || extract_around(sharp, &options, size, point)).await?,
            None => sharp.resize(Resize::from_document(&options)?),
        };
        let mut is_avif = false;
        if let Some((options, output)) = variant.format_options.as_ref().zip(output) {
            is_avif = options.get("format").and_then(format_name) == Some("avif");
            sharp = sharp.to_format(output);
        }
        let trims = is_truthy(variant.trim_options.as_ref());
        if let Some(options) = variant.trim_options.as_ref().filter(|_| trims) {
            sharp = sharp.trim(Trim::from_value(options)?);
        }
        let Encoded { data, format, .. } = collection.encode(sharp, &req).await?;
        let mime_type = match format {
            Format::Avif if !is_avif => "image/heif",
            format => format.mime_type(),
        };
        let size = Sharp::size_of(&data);
        Ok(Some(TransformedVariant {
            width: size.map(|size| size.0),
            height: size.map(|size| size.1),
            file: File {
                mimetype: mime_type.into(),
                name: source.filename.clone(),
                size: data.len() as u64,
                data,
                ..File::default()
            },
        }))
    }
}

fn format_name(format: &Value) -> Option<&str> {
    format.as_str().or_else(|| format.get("id")?.as_str())
}

fn check_dynamic(config: &Config, only: &[String]) -> Result<()> {
    let has_uploads = |slug: &&String| {
        let mut collections = config.collections.iter();
        collections.any(|one| one.slug == **slug && one.upload.is_enabled())
    };
    let wrong = only.iter().filter(|slug| !has_uploads(slug));
    let wrong: Vec<_> = wrong.map(|slug| format!("\"{slug}\"")).collect();
    if wrong.is_empty() {
        return Ok(());
    }
    Err(Error::internal(format!(
        "Invalid `sharpTransformer({{ dynamic: {{ collections }} }})` configuration: not an \
         upload-enabled collection: {}.",
        wrong.join(", ")
    )))
}

struct Opened {
    animated: Sharp,
    data: Bytes,
    still: Sharp,
}

impl Opened {
    fn sharp(&self, is_animated: bool) -> Sharp {
        match is_animated {
            true => self.animated.clone(),
            false => self.still.clone(),
        }
    }

    fn is_shown_upright(&self) -> bool {
        matches!(format_of(&self.data), Some(Format::Jpeg | Format::Png))
    }

    fn shown_size(&self) -> Option<(u32, u32)> {
        match self.is_shown_upright() {
            true => Sharp::upright_size_of(&self.data),
            false => Sharp::size_of(&self.data),
        }
    }

    async fn still_format(&self, output: Option<&Output>) -> Result<Option<Format>> {
        let format = output.and_then(|output| output.format);
        let Some(format) = format.filter(|format| !format.can_be_animated()) else {
            return Ok(None);
        };
        let animated = self.animated.clone();
        let metadata = compute(move || animated.metadata()).await?;
        Ok(metadata.page_height.map(|_| format))
    }
}

async fn open(source: &FileSource) -> Result<Arc<Opened>> {
    let cell = source.parsed().unwrap_or_else(|| {
        let cell = Arc::<OnceCell<Arc<Opened>>>::default();
        source.keep_parsed(cell.clone());
        cell
    });
    let read = || async {
        let data = source.read(None).await?;
        let animated = Load {
            animated: true,
            ..Load::default()
        };
        Ok::<_, Error>(Arc::new(Opened {
            animated: Sharp::new(data.clone(), animated),
            still: Sharp::new(data.clone(), Load::default()),
            data,
        }))
    };
    cell.get_or_try_init(read).await.cloned()
}

struct Crop {
    height: f64,
    width: f64,
    x: f64,
    y: f64,
}

fn saved_crop(doc: &Document) -> Option<Crop> {
    let crop = doc.get("_transforms")?.get("crop")?;
    let side = |name: &str| crop.get(name)?.as_f64();
    Some(Crop {
        height: side("height")?,
        width: side("width")?,
        x: side("x")?,
        y: side("y")?,
    })
}

impl Crop {
    fn region(&self, size: (f64, f64)) -> Result<Region> {
        let (width, height) = (self.width.min(size.0), self.height.min(size.1));
        let side = |name: &str, side: f64| {
            let is_whole = side.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&side);
            let value = cargohold_contracts::js_number(side);
            let side = is_whole.then_some(side as u32);
            side.ok_or_else(|| invalid(name, "integer", &value))
        };
        Ok(Region {
            left: side("left", self.x.min(size.0 - width))?,
            top: side("top", self.y.min(size.1 - height))?,
            width: side("width", width)?,
            height: side("height", height)?,
        })
    }
}

impl SharpCollection {
    async fn crop_file(
        &self,
        req: &Req,
        crop: &Crop,
        opened: &Opened,
        size: (u32, u32),
        is_animated: bool,
    ) -> Result<Option<Bytes>> {
        let size = (f64::from(size.0), f64::from(size.1));
        let turn = |sharp: Sharp| match opened.is_shown_upright() {
            true => sharp.rotate(),
            false => sharp,
        };
        let mut cropped = None;
        if size != (crop.width, crop.height) {
            let sharp = turn(opened.sharp(is_animated)).extract(crop.region(size)?);
            cropped = Some(self.encode(sharp, req).await?.data);
        }
        let resize = self.resize_options.as_ref().filter(|options| {
            self.resize_after_crop || !is_truthy(options.get("withoutEnlargement"))
        });
        let Some(options) = resize else {
            return Ok(cropped);
        };
        let names = ["fit", "height", "position", "width", "withoutEnlargement"];
        let options = names.into_iter().filter_map(|name| {
            let value = options.get(name)?;
            is_truthy(Some(value)).then(|| (name.to_owned(), value.clone()))
        });
        let resize = Resize::from_document(&options.collect())?;
        let data = cropped.unwrap_or_else(|| opened.data.clone());
        let sharp = turn(Sharp::new(data, Load::default())).resize(resize);
        Ok(Some(compute(move || sharp.encode()).await?.data))
    }
}
