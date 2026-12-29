use cargohold_contracts::{Document, DocumentExt, Req, Result, Value, document, js_number};
use cargohold_fields::js::{is_number, is_truthy, to_number};

use crate::{
    content::Content,
    probe::{Dimensions, dimensions},
    state::{Problem, invalid, is_same, number_problem, path_of, problem},
    stored::is_built_on_request,
};

const CENTRE: Point = Point { x: 50.0, y: 50.0 };

pub type Size = (f64, f64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rectangle {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Crop {
    area: Rectangle,
    is_in_pixels: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edits {
    crop: Option<Crop>,
    width: Option<f64>,
    height: Option<f64>,
    pub focal_point: Option<Point>,
}

fn round(number: f64) -> f64 {
    (number + 0.5).floor()
}

fn least(left: f64, right: f64) -> f64 {
    match left.is_nan() || right.is_nan() {
        true => f64::NAN,
        false => left.min(right),
    }
}

fn at_least_one(number: f64) -> f64 {
    match number.is_nan() {
        true => number,
        false => number.max(1.0),
    }
}

fn whole_pixels(size: f64) -> f64 {
    at_least_one(round(size))
}

fn number(object: Option<&Document>, key: &str) -> f64 {
    let value = object.and_then(|object| object.get(key));
    value.map_or(f64::NAN, to_number)
}

impl Point {
    pub fn from_value(value: Option<&Value>) -> Option<Self> {
        let point = Some(value?.as_object()?);
        Some(Self {
            x: number(point, "x"),
            y: number(point, "y"),
        })
    }

    fn rounded(self) -> Self {
        Self {
            x: round(self.x),
            y: round(self.y),
        }
    }
}

impl From<Point> for Value {
    fn from(Point { x, y }: Point) -> Self {
        document! { "x": js_number(x), "y": js_number(y) }.into()
    }
}

impl Rectangle {
    fn from_value(value: Option<&Value>) -> Option<Self> {
        let area = Some(value?.as_object()?);
        Some(Self {
            x: number(area, "x"),
            y: number(area, "y"),
            width: number(area, "width"),
            height: number(area, "height"),
        })
    }
}

impl Crop {
    const FULL: Self = Self {
        area: Rectangle {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        },
        is_in_pixels: false,
    };

    fn of_pixels(area: Rectangle, (width, height): Size) -> Self {
        Self {
            area: Rectangle {
                x: area.x / width * 100.0,
                y: area.y / height * 100.0,
                width: area.width / width * 100.0,
                height: area.height / height * 100.0,
            },
            is_in_pixels: false,
        }
    }

    fn in_pixels(self, (width, height): Size) -> Rectangle {
        let scale = |value: f64, size: f64| match self.is_in_pixels {
            true => round(value),
            false => round(value / 100.0 * size),
        };
        let x = least(scale(self.area.x, width), width - 1.0);
        let y = least(scale(self.area.y, height), height - 1.0);
        Rectangle {
            x,
            y,
            width: at_least_one(least(scale(self.area.width, width), width - x)),
            height: at_least_one(least(scale(self.area.height, height), height - y)),
        }
    }

    fn to_save(self, size: Option<Size>, original: Size) -> Option<Rectangle> {
        let area = (self != Self::FULL).then(|| self.in_pixels(original));
        let Some((width, height)) = size else {
            return area;
        };
        let (width, height) = (whole_pixels(width), whole_pixels(height));
        let x = least(area.map_or(0.0, |area| area.x), original.0 - width);
        let y = least(area.map_or(0.0, |area| area.y), original.1 - height);
        let is_whole = x == 0.0 && y == 0.0 && (width, height) == original;
        (!is_whole).then_some(Rectangle {
            x,
            y,
            width,
            height,
        })
    }
}

impl Edits {
    fn of_query(query: &Document) -> Option<Self> {
        let edits = query.get("uploadEdits")?.as_object()?;
        let side = |name: &str| edits.get(name).map(to_number);
        let crop = edits.get("crop").and_then(Value::as_object);
        Some(Self {
            crop: Rectangle::from_value(edits.get("crop")).map(|area| Crop {
                area,
                is_in_pixels: crop.and_then(|crop| crop.get("unit")?.as_str()) == Some("px"),
            }),
            width: side("widthInPixels"),
            height: side("heightInPixels"),
            focal_point: Point::from_value(edits.get("focalPoint")),
        })
    }

    pub fn query_crops(query: &Document) -> bool {
        Self::of_query(query).is_some_and(|edits| edits.crop.is_some())
    }

    pub fn query_changes_size(query: &Document) -> bool {
        Self::of_query(query).is_some_and(|edits| edits.changes_size())
    }

    fn changes_size(&self) -> bool {
        let has = |side: Option<f64>| side.is_some_and(|side| side != 0.0);
        self.crop.is_some() || has(self.width) || has(self.height)
    }

    fn size(&self) -> Option<Size> {
        self.crop?;
        Some((self.width?, self.height?))
    }

    fn with_crop(self, area: Rectangle, original: Size) -> Self {
        Self {
            crop: Some(Crop::of_pixels(area, original)),
            width: Some(area.width),
            height: Some(area.height),
            ..self
        }
    }

    pub fn has_edit(&self, data: &Document) -> bool {
        let is_at = |key: &str, side: f64| data.get(key).and_then(Value::as_f64) == Some(side);
        self.changes_size()
            || self
                .focal_point
                .is_some_and(|point| !is_at("focalX", point.x) || !is_at("focalY", point.y))
    }

    pub fn changes_focal_point(&self, current: &Document) -> bool {
        let side = |key: &str| match current.get(key) {
            None | Some(Value::Null) => 50.0,
            Some(value) => value.as_f64().unwrap_or(f64::NAN),
        };
        self.focal_point
            .is_some_and(|point| point.x != side("focalX") || point.y != side("focalY"))
    }

    pub fn resets_crop(&self, original: &Document) -> bool {
        let is_kept = |side: Option<f64>, name: &str| {
            side.is_none_or(|side| original.get(name).and_then(Value::as_f64) == Some(side))
        };
        self.crop == Some(Crop::FULL)
            && is_kept(self.width, "width")
            && is_kept(self.height, "height")
    }

    pub fn with_saved(self, transforms: &Value, original: &Document) -> Self {
        let mut edits = self;
        let crop = Rectangle::from_value(transforms.get("crop"));
        if let (None, Some(area), Some(size)) = (edits.crop, crop, size_of(original)) {
            edits = edits.with_crop(area, size);
        }
        let saved = Point::from_value(transforms.get("focalPoint"));
        edits.focal_point = edits.focal_point.or(saved);
        edits
    }
}

pub fn size_of(doc: &Document) -> Option<Size> {
    let side = |name: &str| doc.get(name)?.as_f64().filter(|side| *side != 0.0);
    Some((side("width")?, side("height")?))
}

fn details_of(stored: &Document) -> (Option<&str>, &Document) {
    let original = stored.get("original").and_then(Value::as_object);
    match original.filter(|original| is_truthy(original.get("width"))) {
        Some(original) => (Some("original"), original),
        None => (None, stored),
    }
}

pub fn changes_crop(query: &Document, data: &Document, stored: &Document) -> bool {
    let crop_of = |doc: &Document| doc.at("_transforms.crop").cloned();
    let submitted = crop_of(data).filter(|crop| is_truthy(Some(crop)));
    Edits::query_crops(query)
        || submitted.is_some_and(|crop| !is_same(Some(&crop), crop_of(stored).as_ref()))
}

pub fn with_upright_size(stored: &Document, content: &Content) -> Option<Document> {
    let Dimensions { width, height } = dimensions(content).ok()??;
    let (place, details) = details_of(stored);
    if width == height || size_of(details) != Some((height as f64, width as f64)) {
        return None;
    }
    let mut doc = stored.clone();
    let details = match place {
        Some(place) => doc.get_mut(place)?.as_object_mut()?,
        None => &mut doc,
    };
    details.insert("width".into(), width.into());
    details.insert("height".into(), height.into());
    Some(doc)
}

fn original_size(current: Option<&Document>, content: Option<&Content>) -> Option<Size> {
    if let Some(content) = content {
        let Dimensions { width, height } = dimensions(content).ok()??;
        return Some((width as f64, height as f64));
    }
    size_of(details_of(current?).1)
}

#[derive(Clone, Debug, PartialEq)]
enum Change {
    None,
    RemoveCrop,
    Set {
        focal_point: Option<Point>,
        transforms: Value,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    change: Change,
    pub edits: Edits,
    pub waits_for_file: bool,
}

impl Resolved {
    pub fn apply(&self, doc: &mut Document) {
        match &self.change {
            Change::None => {}
            Change::RemoveCrop => {
                let transforms = doc.get("_transforms").and_then(Value::as_object);
                let mut transforms = transforms.cloned().unwrap_or_default();
                transforms.shift_remove("crop");
                doc.insert("_transforms".into(), saved(transforms.into()));
            }
            Change::Set {
                focal_point,
                transforms,
            } => {
                if let Some(point) = focal_point {
                    set_focal_point(doc, *point);
                }
                doc.insert("_transforms".into(), transforms.clone());
            }
        }
    }
}

pub fn set_focal_point(doc: &mut Document, point: Point) {
    let Point { x, y } = point.rounded();
    doc.insert("focalX".into(), js_number(x));
    doc.insert("focalY".into(), js_number(y));
}

fn saved(transforms: Value) -> Value {
    match transforms {
        Value::Object(transforms) if transforms.is_empty() => Value::Null,
        transforms => transforms,
    }
}

pub fn of_copy(query: &Document, data: &Document, source: &Document) -> Resolved {
    let mut edits = Edits::of_query(query).unwrap_or_default();
    let has_point = source.contains_key("focalX") && source.contains_key("focalY");
    let side = |name: &str| {
        let own = data.get(name).filter(|own| is_truthy(Some(own)));
        let side = own.or_else(|| source.get(name));
        side.filter(|side| is_number(side))
            .map_or(f64::NAN, to_number)
    };
    let is_kept = |name: &str| is_same(data.get(name), source.get(name));
    if edits.focal_point.is_none() {
        if has_point && is_kept("focalX") && is_kept("focalY") {
            edits = Edits::default();
        } else if has_point {
            edits.focal_point = Some(Point {
                x: side("focalX"),
                y: side("focalY"),
            });
        } else {
            edits.focal_point = given_point(data).or(Some(CENTRE));
        }
    }
    Resolved {
        change: match is_built_on_request(source) {
            true => Change::None,
            false => Change::RemoveCrop,
        },
        edits,
        waits_for_file: false,
    }
}

fn given_point(data: &Document) -> Option<Point> {
    let has = |name: &str| is_truthy(data.get(name));
    (has("focalX") && has("focalY")).then(|| Point {
        x: number(Some(data), "focalX"),
        y: number(Some(data), "focalY"),
    })
}

pub struct Input<'a> {
    pub collection: &'a str,
    pub content: Option<&'a Content>,
    pub data: &'a Document,
    pub can_wait_for_file: bool,
    pub has_focal_point: bool,
    pub req: &'a Req,
    pub stored: Option<&'a Document>,
}

impl Input<'_> {
    fn fail(&self, problem: Problem) -> Result<()> {
        Err(invalid(self.req, self.collection, [problem]))
    }

    fn written_point(&self, queried: Option<Point>, current: Point) -> Option<Point> {
        if queried.is_some() {
            return queried;
        }
        let written = |name: &str| {
            let value = self.data.get(name).filter(|value| is_number(value))?;
            let stored = self.stored.and_then(|stored| stored.get(name)?.as_f64());
            Some(to_number(value)).filter(|value| Some(*value) != stored)
        };
        match (written("focalX"), written("focalY")) {
            (None, None) => None,
            (x, y) => Some(Point {
                x: x.unwrap_or(current.x),
                y: y.unwrap_or(current.y),
            }),
        }
    }

    pub fn resolve(&self) -> Result<Resolved> {
        let mut query = Edits::of_query(&self.req.query);
        let has_new_file = self.content.is_some();
        let is_create = self.stored.is_none();
        let mut edits = query.unwrap_or_default();
        if edits.focal_point.is_none() {
            edits.focal_point = given_point(self.data).or(is_create.then_some(CENTRE));
            if let Some(query) = &mut query {
                query.focal_point = edits.focal_point;
            }
        }
        let query = query.unwrap_or_default();

        let stored = self.stored.and_then(|stored| stored.get("_transforms"));
        let previous = stored.filter(|_| !has_new_file).unwrap_or(&Value::Null);
        let submitted = self.data.get("_transforms");
        if let Some(problem) = submitted.and_then(number_problem) {
            self.fail(problem)?;
        }
        let crop_of = |state: &Value| Rectangle::from_value(state.get("crop"));
        let submitted_crop = submitted.is_some_and(|state| is_truthy(state.get("crop")));
        let is_cropped = submitted_crop || query.crop.is_some();
        let original = (is_cropped || is_truthy(previous.get("crop")))
            .then(|| original_size(self.stored, self.content))
            .flatten();
        if is_cropped && original.is_none() && self.can_wait_for_file {
            return Ok(Resolved {
                change: Change::None,
                edits,
                waits_for_file: true,
            });
        }
        if let Some(submitted) = submitted {
            let crop = || path_of(Some("crop"));
            let found = if submitted_crop && original.is_none() {
                let message = "crop: needs an image with known dimensions";
                Some((crop(), message.into()))
            } else {
                problem(
                    &self.req.cms.config.upload.transformers,
                    submitted,
                    original,
                )?
            };
            if let Some(found) = found {
                self.fail(found)?;
            }
        }
        if let (Some((width, height)), Some((image_width, image_height))) = (query.size(), original)
        {
            let (width, height) = (whole_pixels(width), whole_pixels(height));
            if !(width <= image_width && height <= image_height) {
                let vars = document! {
                    "cropHeight": js_number(height),
                    "cropWidth": js_number(width),
                    "imageHeight": js_number(image_height),
                    "imageWidth": js_number(image_width),
                };
                let message = self.req.t_with("upload:cropLargerThanImage", &vars);
                self.fail((path_of(Some("crop")), message))?;
            }
        }

        let previous_point = Point::from_value(previous.get("focalPoint"));
        let stored_point = self.stored.and_then(|stored| {
            let sides = [stored.get("focalX")?, stored.get("focalY")?];
            let [x, y] = sides.map(|side| is_number(side).then(|| to_number(side)));
            Some(Point { x: x?, y: y? })
        });
        let current = previous_point.or(stored_point).unwrap_or(CENTRE);
        let state = submitted.unwrap_or(previous);
        let mut next = state.as_object().cloned();
        if let (Some(crop), Some(original)) = (query.crop, original) {
            let next = next.get_or_insert_default();
            next.shift_remove("crop");
            if let Some(area) = crop.to_save(query.size(), original) {
                let area = document! {
                    "height": js_number(area.height),
                    "width": js_number(area.width),
                    "x": js_number(area.x),
                    "y": js_number(area.y),
                };
                next.insert("crop".into(), area.into());
            }
        }
        let submitted_point =
            submitted.and_then(|state| Point::from_value(state.get("focalPoint")));
        let written = submitted_point.or_else(|| self.written_point(query.focal_point, current));
        if let Some(written) = written.filter(|written| *written != current) {
            let next = next.get_or_insert_default();
            next.insert("focalPoint".into(), written.into());
        }
        let is_older = previous.is_null() && !has_new_file && !is_create;
        if let Some(next) = &mut next
            && !next.contains_key("focalPoint")
            && is_older
            && current != CENTRE
        {
            next.insert("focalPoint".into(), current.into());
        }

        let next = saved(next.map_or(Value::Null, Value::Object));
        let own_point = Point::from_value(next.get("focalPoint"));
        let is_reset = previous_point.is_some() || has_new_file || submitted == Some(&Value::Null);
        let point = own_point.unwrap_or(if is_reset { CENTRE } else { current });
        let has_change = point != current;
        let point = point.rounded();

        let has_point = edits.focal_point.is_some() || has_change;
        edits.focal_point = has_point.then_some(point);
        if let Some(original) = original {
            let kept_point = (point != CENTRE).then_some(point);
            let has_crop_change = !is_same(previous.get("crop"), next.get("crop"));
            let is_applied = has_new_file || has_crop_change || has_change;
            if edits.crop.is_some() {
                edits.focal_point = edits.focal_point.or(kept_point);
            } else if let Some(area) = crop_of(&next).filter(|_| is_applied) {
                edits.focal_point = edits.focal_point.or(kept_point);
                edits = edits.with_crop(area, original);
            } else if crop_of(previous).is_some() && crop_of(&next).is_none() {
                edits = Edits {
                    crop: Some(Crop::FULL),
                    width: Some(original.0),
                    height: Some(original.1),
                    focal_point: edits.focal_point.or(kept_point),
                };
            }
        }
        let has_point = self.has_focal_point && (own_point.is_some() || has_change);
        Ok(Resolved {
            change: Change::Set {
                focal_point: has_point.then_some(point),
                transforms: next,
            },
            edits,
            waits_for_file: false,
        })
    }
}
