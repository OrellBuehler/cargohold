use cargohold_contracts::{Error, FileContent, Result};
use http::StatusCode;
use tracing::error;
use url::Url;

use super::store::{Blob, Put, Store, Stored};

fn max_age_in(cache_control: &str) -> Option<u64> {
    let mut parts = cache_control.split(',').map(str::trim);
    let text = parts.find_map(|part| part.strip_prefix("max-age="))?;
    let end = text.find(|char: char| !char.is_ascii_digit());
    text[..end.unwrap_or(text.len())].parse().ok()
}

fn check_place(stored: &Stored, to: &str) -> Result<()> {
    let found = &stored.pathname;
    match found == to {
        true => Ok(()),
        false => Err(Error::internal(format!(
            "Vercel Blob assigned an unexpected destination key: {found}"
        ))),
    }
}

impl Store {
    async fn has_size(&self, key: &str, size: u64) -> Result<bool> {
        let found = self.find(key).await?;
        Ok(found.is_some_and(|found| found.size == size))
    }

    async fn check_copy(
        &self,
        copied: &mut Option<Stored>,
        source: &Blob,
        put: &Put<'_>,
    ) -> Result<()> {
        let to = put.pathname;
        let Some(first) = copied.as_ref() else {
            return Ok(());
        };
        check_place(first, to)?;
        if self.has_size(to, source.size).await? {
            return Ok(());
        }
        self.delete(to, Some(&first.etag)).await?;
        *copied = None;
        let response = self.download(Url::parse(&source.url)?, None).await?;
        if !response.status().is_success() {
            let message = format!("Vercel Blob source is not readable: {}", source.url);
            return Err(Error::internal(message));
        }
        let limit = usize::try_from(source.size).unwrap_or(usize::MAX);
        let content = response.into_body().collect(limit).await?;
        let second = self.put(put, FileContent::Bytes(content)).await?;
        check_place(copied.insert(second), to)?;
        match self.has_size(to, source.size).await? {
            true => Ok(()),
            false => Err(Error::internal(format!(
                "Copied Vercel Blob object is not readable at its expected length: {to}"
            ))),
        }
    }

    pub async fn copy_file(&self, from: &str, to: &str) -> Result<()> {
        if from == to {
            return Err(Error::internal(
                "Storage copy requires different source and destination keys",
            ));
        }
        let source = self.find(from).await?;
        let source =
            source.ok_or_else(|| Error::internal(format!("{from} is missing in Vercel Blob")))?;
        if self.find(to).await?.is_some() {
            let message = format!("Storage destination already exists: {to}");
            return Err(Error::api(message, StatusCode::CONFLICT).public(false));
        }
        let put = Put {
            allow_overwrite: false,
            content_type: &source.content_type,
            max_age: max_age_in(&source.cache_control).unwrap_or(self.max_age),
            pathname: to,
        };
        let mut copied = Some(self.copy(from, &put).await?);
        let checked = self.check_copy(&mut copied, &source, &put).await;
        if checked.is_err()
            && let Some(copied) = copied
        {
            let place = &copied.pathname;
            let removed = match place == from || copied.etag.is_empty() {
                true => Err(Error::internal(
                    "Vercel Blob copy did not return a safe destination for cleanup",
                )),
                false => self.delete(place, Some(&copied.etag)).await,
            };
            if let Err(cause) = removed {
                error!("Failed to remove unsuccessful Vercel Blob copy at {place}: {cause:?}");
            }
        }
        checked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_age_of_the_source_is_kept() {
        assert_eq!(max_age_in("public, max-age=60, immutable"), Some(60));
        assert_eq!(max_age_in("max-age=5"), Some(5));
        assert_eq!(max_age_in("public, s-maxage=60"), None);
    }
}
