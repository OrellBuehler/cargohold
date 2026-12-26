use bytes::Bytes;
use cargohold_contracts::{Document, Error, Req, Result, Value, document};
use http::header::CONTENT_TYPE;

use crate::{Header, Js, Key, OrNull, Prop, View, request::read};

#[derive(Debug)]
pub enum FormEntry {
    Text(String),
    File(Bytes, Document),
}

impl Js for FormEntry {
    fn view(&self) -> View<'_> {
        match self {
            Self::Text(text) => View::Text(text.as_str().into()),
            Self::File(_, about) => View::Object(about),
        }
    }
}

impl<'a> Prop<'a> for &'a FormEntry {
    fn prop<'k>(self, key: impl Into<Key<'k>>) -> Option<&'a Value> {
        match self {
            FormEntry::Text(_) => None,
            FormEntry::File(_, about) => about.prop(key),
        }
    }
}

impl OrNull<&FormEntry> {
    pub fn is_file(&self) -> bool {
        matches!(self.0, Some(FormEntry::File(..)))
    }

    pub fn bytes(&self) -> Result<Bytes> {
        match self.0 {
            Some(FormEntry::File(data, _)) => Ok(data.clone()),
            _ => Err(failed("the value of the form is not a file")),
        }
    }

    pub fn text(&self) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.bytes()?).into_owned())
    }
}

#[derive(Debug, Default)]
pub struct FormData(Vec<(String, FormEntry)>);

impl FormData {
    pub fn entry(&self, name: impl Js) -> OrNull<&FormEntry> {
        OrNull(self.named(name).next())
    }

    pub fn all(&self, name: impl Js) -> Value {
        self.named(name).filter_map(Js::to_json).collect()
    }

    pub fn contains(&self, name: impl Js) -> bool {
        self.named(name).next().is_some()
    }

    pub fn entries(&self) -> Value {
        let pairs = self.0.iter().map(|(name, entry)| {
            let entry = entry.to_json().unwrap_or_default();
            Value::Array(vec![name.as_str().into(), entry])
        });
        pairs.collect()
    }

    fn named(&self, name: impl Js) -> impl Iterator<Item = &FormEntry> {
        let name = name.to_text();
        let entries = self.0.iter().filter(move |(own, _)| *own == name);
        entries.map(|(_, entry)| entry)
    }

    fn from_text(body: &[u8]) -> Self {
        let pairs = url::form_urlencoded::parse(body);
        Self(
            pairs
                .map(|(name, value)| (name.into_owned(), FormEntry::Text(value.into_owned())))
                .collect(),
        )
    }

    fn from_parts(body: &Bytes, boundary: &str) -> Option<Self> {
        let line = format!("--{boundary}");
        let between = format!("\r\n--{boundary}");
        let mut at = find(body, line.as_bytes())? + line.len();
        let mut entries = Vec::new();
        while !body[at..].starts_with(b"--") {
            at += find(&body[at..], b"\r\n")? + 2;
            let mut head = Head::default();
            loop {
                let end = at + find(&body[at..], b"\r\n")?;
                let line = String::from_utf8_lossy(&body[at..end]);
                at = end + 2;
                if line.is_empty() {
                    break;
                }
                head.read(&line);
            }
            let end = match body[at - 2..].starts_with(between.as_bytes()) {
                true => at - 2,
                false => at + find(&body[at..], between.as_bytes())?,
            };
            let content = body.slice(at.min(end)..end);
            at = end + between.len();
            entries.push((head.name.clone()?, head.entry(content)));
        }
        Some(Self(entries))
    }
}

#[derive(Default)]
struct Head {
    name: Option<String>,
    file_name: Option<String>,
    mimetype: Option<String>,
}

impl Head {
    fn read(&mut self, line: &str) {
        let Some((name, value)) = line.split_once(':') else {
            return;
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "content-disposition" => {
                self.name = parameter(value, "name");
                self.file_name = parameter(value, "filename");
            }
            "content-type" => self.mimetype = Some(value.trim().into()),
            _ => {}
        }
    }

    fn entry(self, content: Bytes) -> FormEntry {
        let Some(name) = self.file_name else {
            let text = String::from_utf8_lossy(&content);
            return FormEntry::Text(text.trim_start_matches('\u{feff}').into());
        };
        let about = document! {
            "name": name,
            "size": content.len() as u64,
            "type": self.mimetype.unwrap_or_else(|| "text/plain".into()),
        };
        FormEntry::File(content, about)
    }
}

fn parameter(header: &str, wanted: &str) -> Option<String> {
    let mut rest = header.split_once(';')?.1;
    loop {
        let (name, value) = rest.split_once('=')?;
        let value = value.trim_start();
        let (value, next) = match value.strip_prefix('"') {
            Some(value) => {
                let (value, next) = value.split_once('"')?;
                (value, next.split_once(';').map_or("", |(_, next)| next))
            }
            None => value.split_once(';').unwrap_or((value, "")),
        };
        if name.trim().eq_ignore_ascii_case(wanted) {
            let value = value.trim().replace("%22", "\"");
            return Some(value.replace("%0D", "\r").replace("%0A", "\n"));
        }
        rest = next;
    }
}

fn find(text: &[u8], wanted: &[u8]) -> Option<usize> {
    let mut places = text.windows(wanted.len());
    places.position(|part| part == wanted)
}

fn failed(message: &str) -> Error {
    Error::internal(message).with_name("TypeError")
}

pub async fn read_form(req: &Req) -> Result<FormData> {
    let content_type = req.headers.header(CONTENT_TYPE.as_str()).to_text();
    let essence = str::split(&content_type, ';')
        .next()
        .unwrap_or_default()
        .trim();
    let form = match essence.to_ascii_lowercase().as_str() {
        "application/x-www-form-urlencoded" => Some(FormData::from_text(&read(req).await?)),
        "multipart/form-data" => match parameter(&content_type, "boundary") {
            Some(boundary) => FormData::from_parts(&read(req).await?, &boundary),
            None => None,
        },
        _ => None,
    };
    form.ok_or_else(|| failed("Failed to parse body as FormData."))
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    #[test]
    fn parts_are_texts_or_files() {
        let body = "ignored\r\n--a b\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\n\u{feff}Grüezi\r\n\
            --a b\r\ncontent-disposition: form-data; name=\"tag\"\r\n\r\n\r\n\
            --a b\r\ncontent-disposition: form-data; name=\"tag\"\r\n\r\nx\r\ny\r\n\
            --a b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a;%22b%22.png\"\r\nContent-Type: image/png\r\n\r\n\u{1}--a\r\n\
            --a b--\r\n";
        let form = FormData::from_parts(&body.into(), "a b").unwrap();
        assert!(form.entry("title").is("Grüezi") && form.contains("title"));
        assert_eq!(form.all("tag"), json!(["", "x\r\ny"]));
        let file = form.entry("file");
        assert!(file.is_file() && file.type_of() == "object");
        assert!(file.prop("name").is("a;\"b\".png") && file.prop("size").is(4));
        assert!(file.prop("type").is("image/png"));
        assert_eq!(file.bytes().unwrap(), "\u{1}--a");
        assert_eq!(file.text().unwrap(), "\u{1}--a");
        assert!(form.entry("missing").is_null() && form.entry("title").bytes().is_err());
        assert!(FormData::from_parts(&body[..200].to_string().into(), "a b").is_none());
        assert!(FormData::from_parts(&"--a\r\n\r\n\r\n--a--".into(), "a").is_none());
    }

    #[test]
    fn addresses_hold_forms_too() {
        let form = FormData::from_text(b"a=1+2&b=%C3%A4&a=3");
        assert!(form.entry("a").is("1 2") && form.entry("b").is("ä"));
        assert_eq!(
            form.entries(),
            json!([["a", "1 2"], ["b", "ä"], ["a", "3"]])
        );
    }
}
