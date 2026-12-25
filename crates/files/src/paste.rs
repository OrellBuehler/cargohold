use std::time::Duration;

use cargohold_auth::without_cross_site_user;
use cargohold_contracts::{
    AccessArgs, DocumentExt, Error, Req, Response, Result, Upload, execute_access,
};
use http::{
    HeaderMap, HeaderValue, StatusCode,
    header::{CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE},
};
use tokio::time::timeout;
use url::Url;

use crate::{
    address::check_policy,
    fetch::{Fetched, fetch},
    names::{base_name, encode},
};

const TIMEOUT: Duration = Duration::from_secs(30);

pub async fn paste_url(req: Req) -> Result<Response> {
    let req = without_cross_site_user(&req);
    let slug = req.route_params.text("collection").unwrap_or_default();
    let collection = req.cms.collection(slug)?.clone();
    if req.user.is_none() {
        return Err(Error::forbidden(&req.i18n));
    }
    let access = if req.route_params.text("id").is_some() {
        &collection.access.update
    } else {
        &collection.access.create
    };
    let args = AccessArgs::new(&req, &collection.slug);
    execute_access(access.as_ref(), args, false).await?;

    let source = req.query.text("src").filter(|source| !source.is_empty());
    let source = source
        .ok_or_else(|| Error::api("A valid URL string is required.", StatusCode::BAD_REQUEST))?;
    let upload = collection.upload.get().cloned().unwrap_or_default();
    let url = check_policy(&upload, source, true)?;
    copy(&upload, url).await
}

async fn copy(upload: &Upload, url: Url) -> Result<Response> {
    let fetched = fetch(upload, url, false, |_| HeaderMap::new());
    let fetched = timeout(TIMEOUT, fetched).await??;
    let status = fetched.response.status();
    if !status.is_success() {
        return Err(Error::api(
            "Failed to fetch the file from the provided URL.",
            status,
        ));
    }
    let headers = headers(&fetched)?;
    let mut response = Response::new(fetched.into_body());
    *response.headers_mut() = headers;
    Ok(response)
}

fn headers(fetched: &Fetched) -> Result<HeaderMap> {
    let name = fetched.url.path().rsplit('/').next().unwrap_or_default();
    let name = base_name(&percent_encoding::percent_decode_str(name).decode_utf8()?)?;
    let plain = name.replace(['"', '\\', '\r', '\n'], "_");
    let mut encoded = encode(&name);
    for (char, code) in [("'", "%27"), ("(", "%28"), (")", "%29")] {
        encoded = encoded.replace(char, code);
    }
    let disposition = format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{encoded}");
    let given = fetched.response.headers();
    let unknown = HeaderValue::from_static("application/octet-stream");
    let content_type = given.get(CONTENT_TYPE).cloned().unwrap_or(unknown);
    let mut headers = HeaderMap::from_iter([
        (CONTENT_DISPOSITION, disposition.try_into()?),
        (CONTENT_TYPE, content_type),
    ]);
    headers.extend(
        given
            .get(CONTENT_LENGTH)
            .map(|length| (CONTENT_LENGTH, length.clone())),
    );
    Ok(headers)
}
