use crate::options::{Fit, Position, Resize};

pub fn resolve_shrink(size: (f64, f64), target: (u32, u32), resize: &Resize) -> (f64, f64) {
    let (width, height) = size;
    let across = width / f64::from(target.0);
    let down = height / f64::from(target.1);
    let (mut across, mut down) = match (target.0 > 0, target.1 > 0, resize.fit) {
        (true, true, Fit::Cover | Fit::Outside) => (across.min(down), across.min(down)),
        (true, true, Fit::Contain | Fit::Inside) => (across.max(down), across.max(down)),
        (true, true, Fit::Fill) => (across, down),
        (true, false, Fit::Fill) => (across, 1.0),
        (true, false, _) => (across, across),
        (false, true, Fit::Fill) => (1.0, down),
        (false, true, _) => (down, down),
        (false, false, _) => (1.0, 1.0),
    };
    if resize.without_reduction {
        across = across.min(1.0);
        down = down.min(1.0);
    } else if resize.without_enlargement {
        across = across.max(1.0);
        down = down.max(1.0);
    }
    (across.min(width), down.min(height))
}

pub fn jpeg_shrink(shrink: f64, fast: bool) -> u32 {
    let factor = if fast { 1.0 } else { 2.0 };
    let on_load = [8, 4, 2]
        .into_iter()
        .find(|on_load| shrink >= f64::from(*on_load) * factor)
        .unwrap_or(1);
    if on_load > 1 && shrink as u32 == on_load {
        on_load / 2
    } else {
        on_load
    }
}

pub fn crop_offset(input: (u32, u32), output: (u32, u32), position: Position) -> (u32, u32) {
    let (right, bottom) = (input.0 - output.0, input.1 - output.1);
    let centre = (right.div_ceil(2), bottom.div_ceil(2));
    place(position, centre, (right, bottom))
}

pub fn embed_offset(input: (u32, u32), output: (u32, u32), position: Position) -> (i64, i64) {
    let right = i64::from(output.0) - i64::from(input.0);
    let bottom = i64::from(output.1) - i64::from(input.1);
    place(position, (right / 2, bottom / 2), (right, bottom))
}

fn place<T: Default>(position: Position, centre: (T, T), end: (T, T)) -> (T, T) {
    let start = T::default();
    match position {
        Position::Top => (centre.0, start),
        Position::Right => (end.0, centre.1),
        Position::Bottom => (centre.0, end.1),
        Position::Left => (start, centre.1),
        Position::RightTop => (end.0, start),
        Position::RightBottom => end,
        Position::LeftBottom => (start, end.1),
        Position::LeftTop => (start, T::default()),
        Position::Centre | Position::Entropy | Position::Attention => centre,
    }
}
