use cargohold_contracts::{Document, Error, Result, Value, document};

use crate::names::can_resize;

const CENTRE: Point = Point { x: 50.0, y: 50.0 };

#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    x: f64,
    y: f64,
}

impl Point {
    fn rounded(self) -> Self {
        let round = |side: f64| (side + 0.5).floor();
        Self {
            x: round(self.x),
            y: round(self.y),
        }
    }
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        Value::Bool(is_one) => Some(f64::from(u8::from(*is_one))),
        _ => None,
    }
}

fn point(x: Option<&Value>, y: Option<&Value>) -> Option<Point> {
    Some(Point {
        x: number(x)?,
        y: number(y)?,
    })
}

fn json_number(number: f64) -> Value {
    if number.fract() == 0.0 {
        Value::from(number as i64)
    } else {
        Value::from(number)
    }
}

fn to_saved(transforms: Document) -> Value {
    if transforms.is_empty() {
        Value::Null
    } else {
        transforms.into()
    }
}

pub struct Edits {
    transforms: Value,
    has_focal_point: bool,
    saved: Option<Point>,
    applied: Option<Point>,
}

pub struct Current<'a> {
    pub data: &'a Document,
    pub stored: Option<&'a Document>,
    pub has_new_file: bool,
    pub is_create: bool,
}

impl Edits {
    pub fn new(query: &Document, has_focal_point: bool, current: &Current<'_>) -> Result<Self> {
        let query = query.get("uploadEdits").and_then(Value::as_object);
        let has_edit = |name: &str| query.is_some_and(|edits| edits.contains_key(name));
        let submitted = current.data.get("_transforms");
        if has_edit("crop")
            || has_edit("widthInPixels")
            || has_edit("heightInPixels")
            || submitted.is_some_and(|transforms| !transforms.is_null())
        {
            return Err(Error::not_implemented("cropping images"));
        }
        let get = |name: &str| current.data.get(name);
        let queried = query
            .and_then(|edits| edits.get("focalPoint")?.as_object())
            .and_then(|focal| point(focal.get("x"), focal.get("y")));
        let given = point(get("focalX"), get("focalY"));
        let given = given.filter(|given| given.x != 0.0 && given.y != 0.0);
        let requested = queried
            .or(given)
            .or_else(|| current.is_create.then_some(CENTRE));

        let previous = current.stored.and_then(|doc| doc.get("_transforms"));
        let previous = previous.filter(|_| !current.has_new_file && submitted.is_none());
        let previous = previous.and_then(Value::as_object);
        let saved = previous.and_then(|previous| {
            let focal = previous.get("focalPoint")?;
            point(focal.get("x"), focal.get("y"))
        });
        let stored = |name: &str| current.stored.and_then(|doc| doc.get(name));
        let now = saved
            .or_else(|| point(stored("focalX"), stored("focalY")))
            .unwrap_or(CENTRE);
        let changed = |name: &str| {
            number(get(name)).filter(|value| stored(name).and_then(Value::as_f64) != Some(*value))
        };
        let written = queried.or(match (changed("focalX"), changed("focalY")) {
            (None, None) => None,
            (x, y) => Some(Point {
                x: x.unwrap_or(now.x),
                y: y.unwrap_or(now.y),
            }),
        });
        let written = written.filter(|written| *written != now);

        let mut transforms = previous.cloned().unwrap_or_default();
        if let Some(Point { x, y }) = written {
            let focal = document! { "x": json_number(x), "y": json_number(y) };
            transforms.insert("focalPoint".into(), focal.into());
        }
        let is_reset = saved.is_some() || current.has_new_file || submitted.is_some();
        let kept = if is_reset { CENTRE } else { now };
        let next = written.or(saved).unwrap_or(kept);
        let has_change = next != now;
        Ok(Self {
            has_focal_point,
            saved: (written.or(saved).is_some() || has_change).then(|| next.rounded()),
            applied: (requested.is_some() || has_change).then(|| next.rounded()),
            transforms: to_saved(transforms),
        })
    }

    pub fn of_copy(has_focal_point: bool, data: &Document, source: &Document) -> Self {
        let side = |name: &str| {
            let given = number(data.get(name)).filter(|given| *given != 0.0);
            given.or_else(|| number(source.get(name))).unwrap_or(50.0)
        };
        let transforms = source.get("_transforms").and_then(Value::as_object);
        let mut transforms = transforms.cloned().unwrap_or_default();
        transforms.shift_remove("crop");
        let focal = transforms.get("focalPoint").and_then(Value::as_object);
        let applied = Point {
            x: side("focalX"),
            y: side("focalY"),
        };
        Self {
            has_focal_point,
            saved: focal
                .and_then(|focal| point(focal.get("x"), focal.get("y")))
                .map(Point::rounded),
            applied: Some(applied.rounded()),
            transforms: to_saved(transforms),
        }
    }

    pub fn changes_focal_point(&self, data: &Document) -> bool {
        self.applied
            .is_some_and(|applied| point(data.get("focalX"), data.get("focalY")) != Some(applied))
    }

    pub fn apply(&self, data: &mut Document, mime_type: Option<&str>) {
        let applied = self.applied.filter(|_| mime_type.is_some_and(can_resize));
        let point = self.saved.or(applied).filter(|_| self.has_focal_point);
        if let Some(Point { x, y }) = point {
            data.insert("focalX".into(), json_number(x));
            data.insert("focalY".into(), json_number(y));
        }
        data.insert("_transforms".into(), self.transforms.clone());
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    fn saved(query: Value, data: Document, stored: Option<Document>, has_new_file: bool) -> Value {
        let query = query.as_object().unwrap();
        let current = Current {
            data: &data,
            stored: stored.as_ref(),
            has_new_file,
            is_create: stored.is_none(),
        };
        let mut saved = Document::new();
        let edits = Edits::new(query, true, &current).unwrap();
        edits.apply(&mut saved, has_new_file.then_some("image/png"));
        saved.into()
    }

    #[test]
    fn a_new_image_starts_from_the_centre() {
        let centre = json!({ "focalX": 50, "focalY": 50, "_transforms": null });
        assert_eq!(saved(json!({}), document! {}, None, true), centre);
        let old = document! { "focalX": 10, "focalY": 20, "_transforms": null };
        assert_eq!(saved(json!({}), document! {}, Some(old), true), centre);
    }

    #[test]
    fn a_written_focal_point_is_saved() {
        let query = json!({ "uploadEdits": { "focalPoint": { "x": "10.4", "y": "20.5" } } });
        let written = json!({
            "focalX": 10, "focalY": 21, "_transforms": { "focalPoint": { "x": 10.4, "y": 20.5 } },
        });
        assert_eq!(saved(query, document! {}, None, true), written);

        let old = document! { "focalX": 10, "focalY": 20 };
        assert_eq!(
            saved(json!({}), old.clone(), Some(old.clone()), false),
            json!({ "_transforms": null })
        );
        assert_eq!(
            saved(json!({}), document! { "focalY": 30 }, Some(old), false),
            json!({
                "focalX": 10, "focalY": 30, "_transforms": { "focalPoint": { "x": 10, "y": 30 } },
            })
        );
    }
}
