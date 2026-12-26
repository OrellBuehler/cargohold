use cargohold_contracts::{Document, Result};
use cargohold_fields::js::is_truthy;

use crate::{
    options::Resize,
    sharp::{Region, Sharp},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Omit,
    Resize,
    ResizeWithFocalPoint,
}

pub fn action(options: &Document, size: (u32, u32), has_focal_point: bool) -> Action {
    let side = |name: &str| options.get(name).and_then(|side| side.as_f64());
    let (width, height) = (side("width"), side("height"));
    let is_smaller =
        |own: u32, wanted: Option<f64>| wanted.is_some_and(|wanted| f64::from(own) < wanted);
    let smaller_x = is_smaller(size.0, width);
    let smaller_y = is_smaller(size.1, height);
    let has_both = [width, height]
        .iter()
        .all(|side| side.unwrap_or(0.0) != 0.0);
    let would_enlarge = match has_both {
        true => smaller_x && smaller_y,
        false => smaller_x || smaller_y,
    };
    if would_enlarge && !options.contains_key("withoutEnlargement") {
        return Action::Omit;
    }
    let flag = |name: &str| is_truthy(options.get(name));
    let fit = options.get("fit").and_then(|fit| fit.as_str());
    let has_same_shape = width
        .zip(height)
        .is_some_and(|(width, height)| width / height == f64::from(size.0) / f64::from(size.1));
    if matches!(fit, Some("contain" | "inside"))
        || width.is_none() && height.is_none()
        || has_same_shape
        || flag("withoutEnlargement") && (smaller_x || smaller_y)
        || flag("withoutReduction") && !smaller_x && !smaller_y
        || !has_focal_point
    {
        return Action::Resize;
    }
    Action::ResizeWithFocalPoint
}

fn round(number: f64) -> f64 {
    (number + 0.5).floor()
}

pub fn saved_focal_point(doc: &Document) -> Option<(f64, f64)> {
    let number = |value: Option<&cargohold_contracts::Value>| value?.as_f64().map(round);
    let saved = doc.get("_transforms").and_then(|one| one.get("focalPoint"));
    if let Some(point) = saved
        && let Some(point) = number(point.get("x")).zip(number(point.get("y")))
    {
        return Some(point);
    }
    let legacy = number(doc.get("focalX")).zip(number(doc.get("focalY")));
    legacy.filter(|point| *point != (50.0, 50.0))
}

pub fn extract_around(
    sharp: Sharp,
    options: &Document,
    size: (u32, u32),
    point: (f64, f64),
) -> Result<Sharp> {
    let metadata = sharp.metadata()?;
    let is_turned = metadata.orientation.is_some_and(|turn| turn >= 5);
    let size = match is_turned {
        true => (size.1, size.0),
        false => size,
    };
    let ratio = f64::from(size.0) / f64::from(size.1);
    let side = |name: &str| {
        let side = options.get(name).and_then(|side| side.as_f64());
        side.filter(|side| *side != 0.0)
    };
    let (width, height) = (side("width"), side("height"));
    let wanted = (
        width.or_else(|| height.map(|height| round(height * ratio))),
        height.or_else(|| width.map(|width| round(width / ratio))),
    );
    let wanted = (
        wanted.0.unwrap_or_else(|| metadata.width.into()),
        wanted.1.unwrap_or_else(|| metadata.height.into()),
    );
    let mut resize = Document::from_iter([("fastShrinkOnLoad".into(), false.into())]);
    let (name, side) = match wanted.0 / wanted.1 < ratio {
        true => ("height", wanted.1),
        false => ("width", wanted.0),
    };
    resize.insert(name.into(), side.into());
    let sharp = sharp.resize(Resize::from_document(&resize)?);
    let resized = sharp.resized_size()?;

    let start = |resized: u32, wanted: f64, point: f64| {
        let resized = f64::from(resized);
        let centre = resized * (point / 100.0);
        let start = match centre + wanted / 2.0 > resized {
            true => resized - wanted,
            false => centre - wanted / 2.0,
        };
        start.max(0.0).floor() as u32
    };
    Ok(sharp.extract(Region {
        left: start(resized.0, wanted.0, point.0),
        top: start(resized.1, wanted.1, point.1),
        width: wanted.0 as u32,
        height: wanted.1 as u32,
    }))
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::document;

    use super::*;

    #[test]
    fn sizes_larger_than_the_image_are_left_out() {
        let square = document! { "width": 400, "height": 300 };
        assert_eq!(action(&square, (200, 200), true), Action::Omit);
        assert_eq!(
            action(&square, (500, 200), true),
            Action::ResizeWithFocalPoint
        );
        let width = document! { "width": 400 };
        assert_eq!(action(&width, (200, 800), true), Action::Omit);
        let enlarged = document! { "width": 400, "withoutEnlargement": false };
        assert_eq!(
            action(&enlarged, (200, 800), true),
            Action::ResizeWithFocalPoint
        );
    }

    #[test]
    fn focal_points_need_a_cut() {
        let square = document! { "width": 200, "height": 200 };
        assert_eq!(action(&square, (400, 400), true), Action::Resize);
        assert_eq!(action(&square, (400, 300), false), Action::Resize);
        let inside = document! { "width": 200, "height": 200, "fit": "inside" };
        assert_eq!(action(&inside, (400, 300), true), Action::Resize);
        let not_larger = document! { "width": 500, "height": 200, "withoutEnlargement": true };
        assert_eq!(action(&not_larger, (400, 300), true), Action::Resize);
    }

    #[test]
    fn the_middle_is_no_saved_focal_point() {
        let point = |doc: Document| saved_focal_point(&doc);
        assert_eq!(point(document! { "focalX": 50, "focalY": 50 }), None);
        assert_eq!(
            point(document! { "focalX": 50, "focalY": 10.5 }),
            Some((50.0, 11.0))
        );
        assert_eq!(
            point(document! { "_transforms": { "focalPoint": { "x": 50, "y": 50 } } }),
            Some((50.0, 50.0))
        );
    }
}
