use cargohold_contracts::{Document, Error, Result, Value};
use fast_image_resize::{FilterType, ResizeAlg};

use crate::colour;

const MAX_SIDE: i64 = 100_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    Contain,
    #[default]
    Cover,
    Fill,
    Inside,
    Outside,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Position {
    #[default]
    Centre,
    Top,
    Right,
    Bottom,
    Left,
    RightTop,
    RightBottom,
    LeftBottom,
    LeftTop,
    Entropy,
    Attention,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kernel {
    Nearest,
    Linear,
    Cubic,
    Mitchell,
    #[default]
    Lanczos3,
}

impl From<Kernel> for ResizeAlg {
    fn from(kernel: Kernel) -> Self {
        Self::Convolution(match kernel {
            Kernel::Nearest => return Self::Nearest,
            Kernel::Linear => FilterType::Bilinear,
            Kernel::Cubic => FilterType::CatmullRom,
            Kernel::Mitchell => FilterType::Mitchell,
            Kernel::Lanczos3 => FilterType::Lanczos3,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Resize {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fit: Fit,
    pub position: Position,
    pub background: [u8; 4],
    pub kernel: Kernel,
    pub without_enlargement: bool,
    pub without_reduction: bool,
    pub fast_shrink_on_load: bool,
}

impl Default for Resize {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            fit: Fit::default(),
            position: Position::default(),
            background: [0, 0, 0, 255],
            kernel: Kernel::default(),
            without_enlargement: false,
            without_reduction: false,
            fast_shrink_on_load: true,
        }
    }
}

impl Resize {
    pub fn new(width: Option<u32>, height: Option<u32>) -> Self {
        Self {
            width,
            height,
            ..Self::default()
        }
    }

    pub fn from_document(options: &Document) -> Result<Self> {
        let mut resize = Self {
            width: side(options, "width")?,
            height: side(options, "height")?,
            ..Self::default()
        };
        if let Some(fit) = defined(options, "fit") {
            resize.fit = parse_fit(fit)?;
        }
        if let Some(position) = defined(options, "position") {
            resize.position = parse_position(position)?;
        }
        if let Some(background) = defined(options, "background") {
            resize.background = colour::parse(background)?;
        }
        if let Some(kernel) = defined(options, "kernel") {
            resize.kernel = parse_kernel(kernel)?;
        }
        flag(
            options,
            "withoutEnlargement",
            &mut resize.without_enlargement,
        )?;
        flag(options, "withoutReduction", &mut resize.without_reduction)?;
        flag(options, "fastShrinkOnLoad", &mut resize.fast_shrink_on_load)?;
        Ok(resize)
    }
}

pub fn parse_fit(fit: &Value) -> Result<Fit> {
    Ok(match fit.as_str() {
        Some("contain") => Fit::Contain,
        Some("cover") => Fit::Cover,
        Some("fill") => Fit::Fill,
        Some("inside") => Fit::Inside,
        Some("outside") => Fit::Outside,
        _ => return Err(invalid("fit", "valid fit", fit)),
    })
}

pub fn parse_position(position: &Value) -> Result<Position> {
    let by_name = match position.as_str() {
        Some("center" | "centre") => Some(Position::Centre),
        Some("top" | "north") => Some(Position::Top),
        Some("right" | "east") => Some(Position::Right),
        Some("bottom" | "south") => Some(Position::Bottom),
        Some("left" | "west") => Some(Position::Left),
        Some("right top" | "northeast") => Some(Position::RightTop),
        Some("right bottom" | "southeast") => Some(Position::RightBottom),
        Some("left bottom" | "southwest") => Some(Position::LeftBottom),
        Some("left top" | "northwest") => Some(Position::LeftTop),
        Some("entropy") => Some(Position::Entropy),
        Some("attention") => Some(Position::Attention),
        _ => None,
    };
    let by_number = || {
        Some(match position.as_u64()? {
            0 => Position::Centre,
            1 => Position::Top,
            2 => Position::Right,
            3 => Position::Bottom,
            4 => Position::Left,
            5 => Position::RightTop,
            6 => Position::RightBottom,
            7 => Position::LeftBottom,
            8 => Position::LeftTop,
            16 => Position::Entropy,
            17 => Position::Attention,
            _ => return None,
        })
    };
    by_name
        .or_else(by_number)
        .ok_or_else(|| invalid("position", "valid position/gravity/strategy", position))
}

fn parse_kernel(kernel: &Value) -> Result<Kernel> {
    Ok(match kernel.as_str() {
        Some("nearest") => Kernel::Nearest,
        Some("linear") => Kernel::Linear,
        Some("cubic") => Kernel::Cubic,
        Some("mitchell") => Kernel::Mitchell,
        Some("lanczos2" | "lanczos3") => Kernel::Lanczos3,
        Some("mks2013" | "mks2021") => {
            return Err(Error::not_implemented(
                "the resize kernels mks2013 and mks2021",
            ));
        }
        _ => return Err(invalid("kernel", "valid kernel name", kernel)),
    })
}

#[derive(Clone, Debug, Default)]
pub struct Trim {
    pub background: Option<[u8; 4]>,
    pub threshold: f64,
    pub line_art: bool,
    pub margin: u32,
}

impl Trim {
    pub fn from_value(options: &Value) -> Result<Self> {
        let mut trim = Self {
            threshold: 10.0,
            ..Self::default()
        };
        let options = match options {
            Value::Null => return Ok(trim),
            Value::Object(options) => options,
            _ => return Err(invalid("trim", "object", options)),
        };
        if let Some(background) = defined(options, "background") {
            trim.background = Some(colour::parse(background)?);
        }
        if let Some(threshold) = defined(options, "threshold") {
            trim.threshold = threshold
                .as_f64()
                .filter(|threshold| *threshold >= 0.0)
                .ok_or_else(|| invalid("threshold", "positive number", threshold))?;
        }
        flag(options, "lineArt", &mut trim.line_art)?;
        if let Some(margin) = integer(options, "margin", 0, 10_000_000)? {
            trim.margin = margin as u32;
        }
        Ok(trim)
    }
}

#[derive(Clone, Debug)]
pub struct Load {
    pub animated: bool,
    pub auto_orient: bool,
    pub first_page: usize,
    pub pages: Option<usize>,
    pub max_pixels: u64,
}

impl Default for Load {
    fn default() -> Self {
        Self {
            animated: false,
            auto_orient: false,
            first_page: 0,
            pages: None,
            max_pixels: 0x3FFF * 0x3FFF,
        }
    }
}

impl Load {
    pub fn from_document(options: &Document) -> Result<Self> {
        let mut load = Self::default();
        flag(options, "animated", &mut load.animated)?;
        flag(options, "autoOrient", &mut load.auto_orient)?;
        if let Some(page) = integer(options, "page", 0, 100_000)? {
            load.first_page = page as usize;
        }
        match integer(options, "pages", -1, 100_000)? {
            Some(-1) => load.animated = true,
            Some(pages) => load.pages = Some(pages.max(1) as usize),
            None => {}
        }
        match defined(options, "limitInputPixels") {
            Some(Value::Bool(limited)) if !limited => load.max_pixels = u64::MAX,
            Some(Value::Bool(_)) | None => {}
            Some(limit) => {
                load.max_pixels = match limit.as_u64() {
                    Some(0) => u64::MAX,
                    Some(limit) => limit,
                    None => {
                        let expected = "positive integer";
                        return Err(invalid("limitInputPixels", expected, limit));
                    }
                };
            }
        }
        const NOT_THERE: [&str; 8] = [
            "create",
            "ignoreIcc",
            "join",
            "level",
            "raw",
            "subifd",
            "text",
            "tiff",
        ];
        match NOT_THERE
            .iter()
            .find(|name| defined(options, name).is_some())
        {
            Some(name) => Err(Error::not_implemented(&format!("the image option {name}"))),
            None => Ok(load),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Avif,
    Gif,
    Jpeg,
    Png,
    Tiff,
    Webp,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Self::Avif => "avif",
            Self::Gif => "gif",
            Self::Jpeg => "jpeg",
            Self::Png => "png",
            Self::Tiff => "tiff",
            Self::Webp => "webp",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Avif => "image/avif",
            Self::Gif => "image/gif",
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Tiff => "image/tiff",
            Self::Webp => "image/webp",
        }
    }

    fn parse(name: &Value) -> Result<Self> {
        let id = match name {
            Value::Object(format) => format.get("id").and_then(Value::as_str),
            name => name.as_str(),
        };
        let id = id.map(str::to_lowercase);
        Ok(match id.as_deref() {
            Some("avif") => Self::Avif,
            Some("gif") => Self::Gif,
            Some("jpeg" | "jpg" | "jpe") => Self::Jpeg,
            Some("png") => Self::Png,
            Some("tiff" | "tif") => Self::Tiff,
            Some("webp") => Self::Webp,
            Some("jp2" | "jpx" | "j2k" | "j2c") => {
                return Err(Error::internal(
                    "JP2 output requires libvips with support for OpenJPEG",
                ));
            }
            Some(other @ ("heic" | "heif" | "jxl" | "raw" | "tile" | "dz")) => {
                return Err(Error::not_implemented(&format!("the image format {other}")));
            }
            _ => {
                return Err(invalid(
                    "format",
                    "one of: heic, heif, avif, jpeg, jpg, jpe, tile, dz, png, raw, tiff, tif, webp, gif, jp2, jpx, j2k, j2c, jxl",
                    name,
                ));
            }
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub enum WebpPreset {
    Default,
    Photo,
    Picture,
    Drawing,
    Icon,
    Text,
}

#[derive(Clone, Debug)]
pub struct Output {
    pub format: Option<Format>,
    pub quality: Option<u8>,
    pub alpha_quality: Option<u8>,
    pub lossless: bool,
    pub near_lossless: bool,
    pub smart_subsample: bool,
    pub exact: bool,
    pub preset: WebpPreset,
    pub effort: Option<u8>,
    pub progressive: bool,
    pub full_chroma: Option<bool>,
    pub optimise_coding: bool,
    pub quantisation_table: u8,
    pub compression_level: u8,
    pub adaptive_filtering: bool,
    pub palette: bool,
    pub colours: u16,
    pub bit_depth: u8,
    pub drops_alpha: bool,
    pub loops: Option<u16>,
    pub delay: Vec<u32>,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            format: None,
            quality: None,
            alpha_quality: None,
            lossless: false,
            near_lossless: false,
            smart_subsample: false,
            exact: false,
            preset: WebpPreset::Default,
            effort: None,
            progressive: false,
            full_chroma: None,
            optimise_coding: true,
            quantisation_table: 0,
            compression_level: 6,
            adaptive_filtering: false,
            palette: false,
            colours: 256,
            bit_depth: 8,
            drops_alpha: true,
            loops: None,
            delay: Vec::new(),
        }
    }
}

impl Output {
    pub fn from_document(options: &Document) -> Result<Self> {
        let format = Format::parse(options.get("format").unwrap_or(&Value::Null))?;
        let empty = Document::new();
        let options = options.get("options").and_then(Value::as_object);
        let options = options.unwrap_or(&empty);
        let mut output = Self::default();
        if defined(options, "force") != Some(&Value::Bool(false)) {
            output.format = Some(format);
        }
        let lowest_quality = if format == Format::Png { 0 } else { 1 };
        let quality = integer(options, "quality", lowest_quality, 100)?;
        output.quality = quality.map(|quality| quality as u8);
        flag(options, "progressive", &mut output.progressive)?;
        match format {
            Format::Jpeg => output.read_jpeg(options)?,
            Format::Png => output.read_png(options)?,
            Format::Webp => output.read_webp(options)?,
            Format::Gif => {
                output.read_colours(options)?;
                output.effort = integer(options, "effort", 1, 10)?.map(|effort| effort as u8);
                output.read_animation(options)?;
            }
            Format::Avif => {
                flag(options, "lossless", &mut output.lossless)?;
                output.effort = integer(options, "effort", 0, 9)?.map(|effort| effort as u8);
                output.read_chroma(options)?;
                if let Some(depth) = defined(options, "bitdepth") {
                    output.bit_depth = match depth.as_u64() {
                        Some(depth @ (8 | 10 | 12)) => depth as u8,
                        _ => return Err(invalid("bitdepth", "8, 10 or 12", depth)),
                    };
                }
            }
            Format::Tiff => {
                let compression = defined(options, "compression").and_then(Value::as_str);
                output.drops_alpha = compression.is_none_or(|compression| compression == "jpeg");
            }
        }
        Ok(output)
    }

    fn read_jpeg(&mut self, options: &Document) -> Result<()> {
        self.read_chroma(options)?;
        flag(options, "optimiseCoding", &mut self.optimise_coding)?;
        flag(options, "optimizeCoding", &mut self.optimise_coding)?;
        let mut is_mozjpeg = false;
        flag(options, "mozjpeg", &mut is_mozjpeg)?;
        if is_mozjpeg {
            self.progressive = true;
            self.quantisation_table = 3;
        }
        for name in ["optimiseScans", "optimizeScans"] {
            let mut optimises_scans = false;
            flag(options, name, &mut optimises_scans)?;
            self.progressive |= optimises_scans;
        }
        for name in ["quantisationTable", "quantizationTable"] {
            if let Some(table) = integer(options, name, 0, 8)? {
                self.quantisation_table = table as u8;
            }
        }
        Ok(())
    }

    fn read_png(&mut self, options: &Document) -> Result<()> {
        if let Some(level) = integer(options, "compressionLevel", 0, 9)? {
            self.compression_level = level as u8;
        }
        flag(options, "adaptiveFiltering", &mut self.adaptive_filtering)?;
        self.read_colours(options)?;
        self.palette = ["quality", "effort", "colours", "colors", "dither"]
            .iter()
            .any(|name| defined(options, name).is_some());
        flag(options, "palette", &mut self.palette)
    }

    fn read_webp(&mut self, options: &Document) -> Result<()> {
        let alpha_quality = integer(options, "alphaQuality", 0, 100)?;
        self.alpha_quality = alpha_quality.map(|quality| quality as u8);
        flag(options, "lossless", &mut self.lossless)?;
        flag(options, "nearLossless", &mut self.near_lossless)?;
        flag(options, "smartSubsample", &mut self.smart_subsample)?;
        flag(options, "smartDeblock", &mut false)?;
        if let Some(preset) = defined(options, "preset") {
            self.preset = match preset.as_str() {
                Some("default") => WebpPreset::Default,
                Some("photo") => WebpPreset::Photo,
                Some("picture") => WebpPreset::Picture,
                Some("drawing") => WebpPreset::Drawing,
                Some("icon") => WebpPreset::Icon,
                Some("text") => WebpPreset::Text,
                _ => {
                    let expected = "one of: default, photo, picture, drawing, icon, text";
                    return Err(invalid("preset", expected, preset));
                }
            };
        }
        self.effort = integer(options, "effort", 0, 6)?.map(|effort| effort as u8);
        for name in ["minSize", "mixed"] {
            flag(options, name, &mut false)?;
        }
        flag(options, "exact", &mut self.exact)?;
        self.read_animation(options)
    }

    fn read_chroma(&mut self, options: &Document) -> Result<()> {
        if let Some(chroma) = defined(options, "chromaSubsampling") {
            self.full_chroma = Some(match chroma.as_str() {
                Some("4:2:0") => false,
                Some("4:4:4") => true,
                _ => return Err(invalid("chromaSubsampling", "one of: 4:2:0, 4:4:4", chroma)),
            });
        }
        Ok(())
    }

    fn read_colours(&mut self, options: &Document) -> Result<()> {
        for name in ["colors", "colours"] {
            if let Some(colours) = integer(options, name, 2, 256)? {
                self.colours = match colours {
                    2 => 2,
                    3..=4 => 4,
                    5..=16 => 16,
                    _ => 256,
                };
            }
        }
        Ok(())
    }

    fn read_animation(&mut self, options: &Document) -> Result<()> {
        self.loops = integer(options, "loop", 0, 65535)?.map(|loops| loops as u16);
        let Some(delay) = defined(options, "delay") else {
            return Ok(());
        };
        let delays = match delay {
            Value::Array(delays) if !delays.is_empty() => delays.as_slice(),
            delay => std::slice::from_ref(delay),
        };
        let delays = delays.iter().map(|delay| {
            let delay = delay.as_u64().filter(|delay| *delay <= 65535)?;
            Some(delay as u32)
        });
        self.delay = delays.collect::<Option<_>>().ok_or_else(|| {
            let expected = "integer or an array of integers between 0 and 65535";
            invalid("delay", expected, delay)
        })?;
        Ok(())
    }
}

pub fn defined<'a>(options: &'a Document, name: &str) -> Option<&'a Value> {
    options.get(name).filter(|value| !value.is_null())
}

fn side(options: &Document, name: &str) -> Result<Option<u32>> {
    let Some(side) = defined(options, name) else {
        return Ok(None);
    };
    match whole(side).filter(|side| (1..=MAX_SIDE).contains(side)) {
        Some(side) => Ok(Some(side as u32)),
        None => {
            let expected = "positive integer between 1 and 100000000";
            Err(invalid(name, expected, side))
        }
    }
}

fn integer(options: &Document, name: &str, min: i64, max: i64) -> Result<Option<i64>> {
    let Some(value) = defined(options, name) else {
        return Ok(None);
    };
    match whole(value).filter(|value| (min..=max).contains(value)) {
        Some(value) => Ok(Some(value)),
        None => {
            let expected = format!("integer between {min} and {max}");
            Err(invalid(name, &expected, value))
        }
    }
}

fn whole(value: &Value) -> Option<i64> {
    let number = value.as_f64().filter(|number| number.fract() == 0.0)?;
    Some(number as i64)
}

fn flag(options: &Document, name: &str, target: &mut bool) -> Result<()> {
    match defined(options, name) {
        Some(Value::Bool(value)) => *target = *value,
        Some(value) => return Err(invalid(name, "boolean", value)),
        None => {}
    }
    Ok(())
}

pub fn invalid(name: &str, expected: &str, actual: &Value) -> Error {
    let (shown, kind) = match actual {
        Value::String(text) => (text.clone(), "string"),
        Value::Number(number) => (number.to_string(), "number"),
        Value::Bool(value) => (value.to_string(), "boolean"),
        Value::Null => ("undefined".to_owned(), "undefined"),
        Value::Object(_) => ("[object Object]".to_owned(), "object"),
        Value::Array(_) => (actual.to_string(), "object"),
    };
    let shown: String = shown.chars().take(100).collect();
    Error::internal(format!(
        "Expected {expected} for {name} but received {shown} of type {kind}"
    ))
}
