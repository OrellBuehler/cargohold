use cargohold_contracts::{
    Body, Req, Response, Result, TransformRequestArgs, TransformedRequest, json, json_response,
};
use http::{
    HeaderValue, Method, StatusCode,
    header::{CONTENT_LENGTH, CONTENT_TYPE, RANGE},
};
use url::form_urlencoded;

use crate::{
    options::{Fit, Load, Position, Resize},
    sharp::{Metadata, Sharp},
    transformer::{compute, is_animated},
};

const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

#[derive(Clone, Debug)]
pub struct SharpDynamic {
    pub collections: Option<Vec<String>>,
    pub fit: Fit,
    pub max_height: u32,
    pub max_pixels: u64,
    pub max_width: u32,
    pub position: Position,
    pub without_enlargement: bool,
}

impl Default for SharpDynamic {
    fn default() -> Self {
        Self {
            collections: None,
            fit: Fit::Cover,
            max_height: 4096,
            max_pixels: 16_777_216,
            max_width: 4096,
            position: Position::Centre,
            without_enlargement: false,
        }
    }
}

impl From<bool> for SharpDynamic {
    fn from(_: bool) -> Self {
        Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resizing {
    width: Option<u32>,
    height: Option<u32>,
    without_enlargement: Option<bool>,
}

fn values(query: &str, name: &str) -> Vec<String> {
    let pairs = form_urlencoded::parse(query.as_bytes());
    let pairs = pairs.filter(|(key, _)| key == name);
    pairs.map(|(_, value)| value.into_owned()).collect()
}

fn once(query: &str, name: &str) -> Result<Option<String>, String> {
    let mut values = values(query, name);
    match values.len() {
        0 | 1 => Ok(values.pop()),
        _ => Err(format!("`{name}` may only be specified once.")),
    }
}

fn side(name: &str, value: Option<String>, max: u32) -> Result<Option<u32>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let is_whole = !value.starts_with('0') && value.bytes().all(|byte| byte.is_ascii_digit());
    let number = value.parse::<u64>().ok();
    let number = number.filter(|number| *number <= MAX_SAFE_INTEGER);
    let Some(number) = number.filter(|_| is_whole) else {
        return Err(format!("`{name}` must be a positive integer."));
    };
    match u32::try_from(number).ok().filter(|number| *number <= max) {
        Some(number) => Ok(Some(number)),
        None => Err(format!("`{name}` exceeds the configured maximum of {max}.")),
    }
}

impl Resizing {
    pub fn is_wanted(req: &Req) -> bool {
        let query = req.uri.query().unwrap_or_default();
        let names = ["width", "height", "withoutEnlargement"];
        names.iter().any(|name| !values(query, name).is_empty())
    }

    fn parse(query: &str, limits: &SharpDynamic) -> Result<Self, String> {
        let width = once(query, "width")?;
        let height = once(query, "height")?;
        let without_enlargement = once(query, "withoutEnlargement")?;
        if width.is_none() && height.is_none() {
            return Err("At least one of `width` or `height` is required to resize.".into());
        }
        let width = side("width", width, limits.max_width)?;
        let height = side("height", height, limits.max_height)?;
        let max = limits.max_pixels;
        if let Some((width, height)) = width.zip(height)
            && u64::from(width) * u64::from(height) > max
        {
            return Err(format!(
                "Requested dimensions exceed the configured maximum of {max} pixels."
            ));
        }
        let without_enlargement = match without_enlargement.as_deref() {
            None => None,
            Some("true") => Some(true),
            Some("false") => Some(false),
            Some(_) => return Err("`withoutEnlargement` must be \"true\" or \"false\".".into()),
        };
        Ok(Self {
            width,
            height,
            without_enlargement,
        })
    }

    fn output(&self, metadata: &Metadata, fit: Fit, without_enlargement: bool) -> (f64, f64) {
        let size = (
            f64::from(metadata.width),
            f64::from(metadata.page_height.unwrap_or(metadata.height)),
        );
        let is_turned = metadata.orientation.is_some_and(|turn| turn >= 5);
        let size = match is_turned {
            true => (size.1, size.0),
            false => size,
        };
        let (width, height) = (self.width.map(f64::from), self.height.map(f64::from));
        let scale = match (width, height) {
            (Some(width), Some(height)) if fit != Fit::Outside => return (width, height),
            (Some(width), Some(height)) => (width / size.0).max(height / size.1),
            (Some(width), None) => width / size.0,
            (None, Some(height)) => height / size.1,
            (None, None) => 1.0,
        };
        let scale = match without_enlargement {
            true => scale.min(1.0),
            false => scale,
        };
        let round = |side: f64| (side * scale + 0.5).floor();
        (round(size.0), round(size.1))
    }
}

fn answer(status: StatusCode, message: &str) -> Result<TransformedRequest> {
    let body = json!({ "errors": [{ "message": message }] });
    Ok(complete(json_response(status, &body)?))
}

fn complete(response: Response) -> TransformedRequest {
    TransformedRequest {
        is_complete: true,
        response: Some(response),
    }
}

pub async fn handle_request(
    options: SharpDynamic,
    args: TransformRequestArgs,
) -> Result<TransformedRequest> {
    let TransformRequestArgs {
        req,
        mime_type,
        source_file,
        ..
    } = args;
    if !Resizing::is_wanted(&req) {
        return Ok(TransformedRequest::default());
    }
    let query = req.uri.query().unwrap_or_default();
    let resizing = match Resizing::parse(query, &options) {
        Ok(resizing) => resizing,
        Err(message) => return answer(StatusCode::BAD_REQUEST, &message),
    };
    if req
        .headers
        .get(RANGE)
        .is_some_and(|range| !range.is_empty())
    {
        let mut response = Response::default();
        *response.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
        return Ok(complete(response));
    }
    let source = source_file.call(()).await?;
    if !source.status().is_success() {
        return Ok(complete(source));
    }
    let data = source.into_body().collect(usize::MAX).await?;
    let is_animated = is_animated(&mime_type);
    let load = Load {
        animated: is_animated,
        ..Load::default()
    };
    let sharp = Sharp::new(data, load);
    let without_enlargement = resizing
        .without_enlargement
        .unwrap_or(options.without_enlargement);
    let is_known = resizing.width.is_some() && resizing.height.is_some();
    if is_animated || !is_known || options.fit == Fit::Outside {
        let probed = sharp.clone();
        let metadata = compute(move || probed.metadata()).await?;
        let frames = match is_animated {
            true => metadata.pages.unwrap_or(1),
            false => 1,
        };
        let (width, height) = resizing.output(&metadata, options.fit, without_enlargement);
        if width > options.max_width.into()
            || height > options.max_height.into()
            || width * height * frames as f64 > options.max_pixels as f64
        {
            let across = match frames {
                0 | 1 => String::new(),
                frames => format!(" across {frames} frames"),
            };
            return answer(
                StatusCode::BAD_REQUEST,
                &format!(
                    "Requested dimensions ({width}x{height}{across}) exceed the configured maximum."
                ),
            );
        }
    }
    let sharp = sharp.rotate().resize(Resize {
        width: resizing.width,
        height: resizing.height,
        fit: options.fit,
        position: options.position,
        without_enlargement,
        ..Resize::default()
    });
    let data = compute(move || sharp.encode()).await?.data;
    let mut response = Response::default();
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_str(&mime_type)?);
    headers.insert(CONTENT_LENGTH, data.len().into());
    if req.method != Method::HEAD {
        *response.body_mut() = Body::from(data);
    }
    Ok(TransformedRequest {
        is_complete: false,
        response: Some(response),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_queries_are_named() {
        let message = |query: &str| {
            let resizing = Resizing::parse(query, &SharpDynamic::default());
            resizing.err().unwrap_or_default()
        };
        assert_eq!(
            message("width=10&width=2"),
            "`width` may only be specified once."
        );
        assert_eq!(
            message("withoutEnlargement=true"),
            "At least one of `width` or `height` is required to resize."
        );
        for wrong in ["", "0", "01", "-1", "1.5", "abc", "99999999999999999999"] {
            assert_eq!(
                message(&format!("height={wrong}")),
                "`height` must be a positive integer."
            );
        }
        assert_eq!(
            message("width=5000"),
            "`width` exceeds the configured maximum of 4096."
        );
        assert_eq!(
            message("width=10&withoutEnlargement=1"),
            "`withoutEnlargement` must be \"true\" or \"false\"."
        );
        assert_eq!(
            Resizing::parse(
                "width=10&withoutEnlargement=false",
                &SharpDynamic::default()
            ),
            Ok(Resizing {
                width: Some(10),
                height: None,
                without_enlargement: Some(false),
            })
        );
    }
}
