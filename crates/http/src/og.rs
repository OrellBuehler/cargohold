use cargohold_contracts::{Endpoint, Error, Req, Response, Result, json, json_response};
use http::{
    HeaderValue, StatusCode,
    header::{CACHE_CONTROL, CONTENT_TYPE},
};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlinePen},
};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

const FONT: &[u8] = include_bytes!("../assets/roboto-regular.ttf");
const ASCENT: f32 = 1900.0 / 2048.0;
const DESCENT: f32 = 500.0 / 2048.0;
const WIDTH: u32 = 1200;
const HEIGHT: u32 = 630;
const PADDING: f32 = 100.0;
const ICON: f32 = 38.0;

pub(crate) fn endpoint() -> Endpoint {
    Endpoint::get("/og", og_image)
}

async fn og_image(req: Req) -> Result<Response> {
    if req.cms.config.admin.meta.default_og_image_type == "off" {
        let error = json!({ "error": "Open Graph images are disabled" });
        return json_response(StatusCode::BAD_REQUEST, &error);
    }
    let text = |name: &str, length: usize| {
        let text = req.query.get(name).and_then(|text| text.as_str());
        let units: Vec<u16> = text
            .unwrap_or_default()
            .encode_utf16()
            .take(length)
            .collect();
        String::from_utf16_lossy(&units)
    };
    let leader = text("leader", 100).replacen('-', " ", 1);
    let image = draw(&leader, &text("title", 100), &text("description", 200))?;
    let mut response = Response::new(image.into());
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("image/png"));
    let cache = "public, immutable, no-transform, max-age=31536000";
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(cache));
    Ok(response)
}

fn draw(leader: &str, title: &str, description: &str) -> Result<Vec<u8>> {
    let mut canvas = Canvas::new()?;
    let mut top = PADDING;
    if !leader.is_empty() {
        let height = (ASCENT + DESCENT) * 30.0;
        canvas.lines(leader, 30.0, height, &mut top);
        top += 10.0;
    }
    canvas.lines(title, 90.0, 90.0, &mut top);
    top += 40.0;
    canvas.lines(description, 30.0, 30.0, &mut top);
    canvas.icon();
    Ok(canvas.pixmap.encode_png()?)
}

struct Canvas {
    font: FontRef<'static>,
    pixmap: Pixmap,
}

impl Canvas {
    fn new() -> Result<Self> {
        let pixmap = Pixmap::new(WIDTH, HEIGHT);
        let mut pixmap = pixmap.ok_or_else(|| Error::internal("The image has no size"))?;
        pixmap.fill(Color::BLACK);
        Ok(Self {
            font: FontRef::new(FONT)?,
            pixmap,
        })
    }

    fn lines(&mut self, text: &str, size: f32, height: f32, top: &mut f32) {
        for line in self.wrap(text, size) {
            let baseline = *top + (height - (ASCENT + DESCENT) * size) / 2.0 + ASCENT * size;
            self.text(&line, size, baseline);
            *top += height;
        }
    }

    fn wrap(&self, text: &str, size: f32) -> Vec<String> {
        let longest = WIDTH as f32 - 2.0 * PADDING;
        let mut lines: Vec<String> = Vec::new();
        let mut words = text.split_whitespace();
        while let Some(word) = words.next() {
            if let Some(line) = lines.last_mut() {
                let longer = format!("{line} {word}");
                if self.width(&longer, size) <= longest {
                    *line = longer;
                    continue;
                }
                if lines.len() == 2 {
                    lines[1] += " ";
                    lines[1] += word;
                    lines[1].extend(words.by_ref().flat_map(|word| [" ", word]));
                    break;
                }
            }
            lines.push(word.into());
        }
        for line in &mut lines {
            if self.width(line, size) > longest {
                while line.pop().is_some() && self.width(&format!("{line}…"), size) > longest {}
                line.push('…');
            }
        }
        lines
    }

    fn glyphs(&self, text: &str, size: f32) -> impl Iterator<Item = (GlyphId, f32)> {
        let metrics = self
            .font
            .glyph_metrics(Size::new(size), LocationRef::default());
        let glyphs = text
            .chars()
            .filter_map(|char| self.font.charmap().map(char));
        glyphs.map(move |glyph| (glyph, metrics.advance_width(glyph).unwrap_or_default()))
    }

    fn width(&self, text: &str, size: f32) -> f32 {
        self.glyphs(text, size).map(|(_, width)| width).sum()
    }

    fn text(&mut self, text: &str, size: f32, baseline: f32) {
        let mut pen = Pen {
            path: PathBuilder::new(),
            x: PADDING,
            baseline,
        };
        let outlines = self.font.outline_glyphs();
        for (glyph, width) in self.glyphs(text, size) {
            if let Some(outline) = outlines.get(glyph) {
                let settings = DrawSettings::unhinted(Size::new(size), LocationRef::default());
                let _ = outline.draw(settings, &mut pen);
            }
            pen.x += width;
        }
        self.fill(pen.path, Color::WHITE, Transform::identity());
    }

    fn icon(&mut self) {
        let hold = [
            (5.0, 1.0),
            (11.0, 1.0),
            (11.0, 4.0),
            (6.25, 4.0),
            (4.0, 6.25),
            (4.0, 9.75),
            (6.25, 12.0),
            (11.0, 12.0),
            (11.0, 15.0),
            (5.0, 15.0),
            (1.0, 11.0),
            (1.0, 5.0),
        ];
        let block = [(9.0, 5.0), (15.0, 5.0), (15.0, 11.0), (9.0, 11.0)];
        let scale = ICON / 16.0;
        let bottom = HEIGHT as f32 - PADDING;
        let place = Transform::from_row(scale, 0.0, 0.0, scale, PADDING, bottom - ICON);
        let rust = Color::from_rgba8(0xE0, 0x52, 0x2A, 0xFF);
        for (points, color) in [(&hold[..], Color::WHITE), (&block, rust)] {
            let mut path = PathBuilder::new();
            path.move_to(points[0].0, points[0].1);
            for (x, y) in &points[1..] {
                path.line_to(*x, *y);
            }
            path.close();
            self.fill(path, color, place);
        }
    }

    fn fill(&mut self, path: PathBuilder, color: Color, transform: Transform) {
        let Some(path) = path.finish() else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(color);
        self.pixmap
            .fill_path(&path, &paint, FillRule::Winding, transform, None);
    }
}

struct Pen {
    path: PathBuilder,
    x: f32,
    baseline: f32,
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x, self.baseline - y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x, self.baseline - y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (left, base) = (self.x, self.baseline);
        self.path.quad_to(left + cx, base - cy, left + x, base - y);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let (left, base) = (self.x, self.baseline);
        self.path.cubic_to(
            left + ax,
            base - ay,
            left + bx,
            base - by,
            left + x,
            base - y,
        );
    }

    fn close(&mut self) {
        self.path.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_wrapped_and_cut() {
        let canvas = Canvas::new().unwrap();
        assert_eq!(canvas.wrap("  A   short title ", 90.0), ["A short title"]);
        let long = "The quick brown fox jumps over the lazy dog and runs far away from here";
        let lines = canvas.wrap(long, 90.0);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with('…'), "{lines:?}");
        for line in lines.iter().chain(&canvas.wrap(&"w".repeat(100), 90.0)) {
            assert!(canvas.width(line, 90.0) <= 1000.0);
        }
        assert!(canvas.wrap(" ", 90.0).is_empty());
    }

    #[test]
    fn images_show_the_text() {
        let blank = draw("", "", "").unwrap();
        assert!(blank.starts_with(b"\x89PNG"));
        assert_eq!(blank, draw("", "", "  ").unwrap());
        for (leader, title, description) in [("a", "", ""), ("", "a", ""), ("", "", "a")] {
            assert_ne!(blank, draw(leader, title, description).unwrap());
        }
    }
}
