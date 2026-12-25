use std::sync::Arc;

use cargohold_contracts::{Document, Error, Id, Result, Value};
use cargohold_fields::js::{is_truthy, to_text};
use tracing::error;

use super::html::{HtmlOptions, HtmlPopulateArgs, Style, Up, convert, number_text};
use crate::{convert::kind, css_colors::is_safe_color, features::HEADINGS, url::safe_href};

pub(super) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '"' => escaped += "&quot;",
            '&' => escaped += "&amp;",
            '\'' => escaped += "&#39;",
            '<' => escaped += "&lt;",
            '>' => escaped += "&gt;",
            letter => escaped.push(letter),
        }
    }
    escaped
}

fn escape_value(value: Option<&Value>) -> String {
    escape(&value.map_or("undefined".into(), to_text))
}

fn escape_filled(value: Option<&Value>) -> String {
    value
        .filter(|value| !value.is_null())
        .map(|value| escape(&to_text(value)))
        .unwrap_or_default()
}

fn random_id() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| Error::internal(error.to_string()))?;
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let number = u128::from_be_bytes(bytes);
    let text = format!("{number:032x}");
    let (a, b, c, d, e) = (
        &text[..8],
        &text[8..12],
        &text[12..16],
        &text[16..20],
        &text[20..],
    );
    Ok(format!("{a}-{b}-{c}-{d}-{e}"))
}

struct Converting<'a> {
    options: &'a Arc<HtmlOptions>,
    up: &'a Up<'a>,
    style: &'a Style,
}

pub(super) async fn built_in(
    options: &Arc<HtmlOptions>,
    up: &Up<'_>,
    style: &Style,
) -> Result<Option<Option<String>>> {
    let node = Converting { options, up, style };
    Ok(Some(match kind(up.node) {
        "paragraph" => node.paragraph().await,
        "text" => Some(node.text()),
        "linebreak" => Some("<br />".into()),
        "quote" => node.wrapped("blockquote").await,
        "table" => node.table().await,
        "tablecell" => node.table_cell().await,
        "tablerow" => node.table_row().await,
        "heading" => {
            let tag = node.word("tag", &HEADINGS, "h1");
            node.wrapped(tag).await
        }
        "horizontalrule" => Some("<hr />".into()),
        "list" => node.list().await,
        "listitem" => node.list_item().await?,
        "autolink" | "link" => node.link().await,
        "upload" => node.upload().await?,
        "tab" => Some("\t".into()),
        _ => return Ok(None),
    }))
}

impl Converting<'_> {
    fn get(&self, name: &str) -> Option<&Value> {
        self.up.node.get(name)
    }

    fn word<'a>(&'a self, name: &str, allowed: &[&str], other: &'a str) -> &'a str {
        let word = self.get(name).and_then(Value::as_str);
        word.filter(|word| allowed.contains(word)).unwrap_or(other)
    }

    async fn parts(&self) -> Option<Vec<String>> {
        let nodes = self.get("children")?.as_array()?;
        Some(convert(self.options, nodes, self.up).await)
    }

    async fn children(&self) -> Option<String> {
        self.parts().await.map(|parts| parts.concat())
    }

    async fn wrapped(&self, tag: &str) -> Option<String> {
        let children = self.children().await?;
        let Style { dir, style, .. } = self.style;
        Some(format!("<{tag}{dir}{style}>{children}</{tag}>"))
    }

    async fn paragraph(&self) -> Option<String> {
        let Style { dir, style, .. } = self.style;
        let children = self.parts().await?;
        if children.is_empty() {
            return Some(format!("<p{dir}{style}><br /></p>"));
        }
        Some(format!("<p{dir}{style}>{}</p>", children.concat()))
    }

    fn text(&self) -> String {
        let formats = [
            (1, "<strong>", "</strong>"),
            (2, "<em>", "</em>"),
            (
                4,
                "<span style=\"text-decoration: line-through;\">",
                "</span>",
            ),
            (8, "<span style=\"text-decoration: underline;\">", "</span>"),
            (16, "<code>", "</code>"),
            (32, "<sub>", "</sub>"),
            (64, "<sup>", "</sup>"),
        ];
        let format = self.get("format").and_then(Value::as_i64).unwrap_or(0);
        let mut text = escape_value(self.get("text"));
        for (flag, open, close) in formats {
            if format & flag != 0 {
                text = format!("{open}{text}{close}");
            }
        }
        text
    }

    async fn table(&self) -> Option<String> {
        let Style { dir, style, .. } = self.style;
        let children = self.children().await?;
        Some(format!(
            r#"<div{dir}{style} class="lexical-table-container">
        <table class="lexical-table" style="border-collapse: collapse;">
          <tbody>{children}</tbody>
        </table>
      </div>"#
        ))
    }

    async fn table_cell(&self) -> Option<String> {
        let Style { css, dir, .. } = self.style;
        let children = self.children().await?;
        let header = self.get("headerState").and_then(Value::as_f64);
        let header = header.unwrap_or(0.0);
        let tag = if header > 0.0 { "th" } else { "td" };
        let header = number_text(header);
        let mut style = format!("border: var(--stroke-width-small) solid #ccc; padding: 8px;{css}");
        let color = self.get("backgroundColor").and_then(Value::as_str);
        if let Some(color) = color.filter(|color| is_safe_color(color)) {
            style += &format!(" background-color: {color};");
        }
        let span = |name: &str, attribute: &str| {
            let span = self.get(name).and_then(Value::as_f64);
            let span = span.filter(|span| *span > 1.0).map(number_text);
            span.map(|span| format!(" {attribute}=\"{span}\""))
                .unwrap_or_default()
        };
        let columns = span("colSpan", "colspan");
        let rows = span("rowSpan", "rowspan");
        Some(format!(
            r#"<{tag}{dir}
        class="lexical-table-cell lexical-table-cell-header-{header}"
        {columns}
        {rows}
        style="{style}"
      >
        {children}
      </{tag}>
    "#
        ))
    }

    async fn table_row(&self) -> Option<String> {
        let Style { dir, style, .. } = self.style;
        let children = self.children().await?;
        Some(format!(
            r#"<tr{dir}{style} class="lexical-table-row">
        {children}
      </tr>"#
        ))
    }

    async fn list(&self) -> Option<String> {
        let Style { dir, style, .. } = self.style;
        let children = self.children().await?;
        let tag = self.word("tag", &["ol", "ul"], "ul");
        let kind = self.word("listType", &["bullet", "check", "number"], "bullet");
        Some(format!(
            r#"<{tag}{dir}{style} class="list-{kind}">{children}</{tag}>"#
        ))
    }

    async fn list_item(&self) -> Result<Option<String>> {
        let Style { css, dir, .. } = self.style;
        let nodes = self.get("children").and_then(Value::as_array);
        let has_lists = nodes
            .into_iter()
            .flatten()
            .any(|child| child["type"] == "list");
        let Some(children) = self.children().await else {
            return Ok(None);
        };
        let value = escape_value(self.get("value"));
        let parent = self.up.up.and_then(|up| up.node.get("listType"));
        if parent.is_none_or(|kind| kind != "check") {
            let class = if has_lists { "nestedListItem" } else { "" };
            let style = if has_lists {
                "list-style-type: none;"
            } else {
                ""
            };
            return Ok(Some(format!(
                r#"<li{dir}
          class="{class}"
          style="{style}{css}"
          value="{value}"
        >{children}</li>"#
            )));
        }
        let is_checked = is_truthy(self.get("checked"));
        let state = if is_checked { "checked" } else { "unchecked" };
        let nested = if has_lists { " nestedListItem" } else { "" };
        let content = if has_lists {
            children
        } else {
            let id = random_id()?;
            let checked = if is_checked { " checked" } else { "" };
            format!(
                r#"<input{checked} id="{id}" readOnly="true" type="checkbox" />
            <label htmlFor="{id}">{children}</label>
            <br />"#
            )
        };
        Ok(Some(format!(
            r#"<li{dir}
          aria-checked="{is_checked}"
          class="list-item-checkbox list-item-checkbox-{state}{nested}"
          role="checkbox"
          style="list-style-type: none;{css}"
          tabIndex="-1"
          value="{value}"
        >
          {content}
        </li>"#
        )))
    }

    fn href(&self, fields: &Document) -> String {
        let text = |value: Option<&Value>| {
            let value = value.filter(|value| !value.is_null());
            value.map(to_text)
        };
        let is_internal = fields
            .get("linkType")
            .is_some_and(|kind| kind == "internal");
        if kind(self.up.node) == "autolink" || !is_internal {
            return text(fields.get("url")).unwrap_or_default();
        }
        let url = fields.get("doc").and_then(|doc| doc.get("frontendURL"));
        if url.is_none() {
            error!(
                "found an internal link without a frontend URL. Set frontend_url on the linked collection and read the document with a depth of at least 1"
            );
        }
        text(url).unwrap_or_else(|| "#".into())
    }

    async fn link(&self) -> Option<String> {
        let Style { dir, style, .. } = self.style;
        let children = self.children().await?;
        let fields = self.get("fields")?.as_object()?;
        let href = escape(&safe_href(&self.href(fields)));
        let target = if is_truthy(fields.get("newTab")) {
            r#" rel="noopener noreferrer" target="_blank""#
        } else {
            ""
        };
        Some(format!(
            r#"<a{dir}{style} href="{href}"{target}>{children}</a>"#
        ))
    }

    async fn upload(&self) -> Result<Option<String>> {
        let loaded;
        let document = match self.get("value") {
            Some(Value::Object(document)) => document,
            Some(value) => {
                let id = Id::from_value(value);
                let slug = self.get("relationTo").and_then(Value::as_str);
                let (Some(populate), Some(id), Some(slug)) = (&self.options.populate, id, slug)
                else {
                    return Ok(None);
                };
                let args = HtmlPopulateArgs {
                    collection: slug.into(),
                    id,
                    select: None,
                };
                loaded = populate.call(args).await?;
                match &loaded {
                    Some(document) => document,
                    None => return Ok(None),
                }
            }
            None => return Ok(None),
        };
        Ok(self.image(document))
    }

    fn image(&self, document: &Document) -> Option<String> {
        let style = &self.style.style;
        let own = self.get("fields").and_then(|fields| fields.get("alt"));
        let alt = own.filter(|alt| is_truthy(Some(alt)));
        let alt = alt.or_else(|| document.get("alt").filter(|alt| is_truthy(Some(alt))));
        let alt = escape_filled(alt);
        let url = document.get("url").and_then(Value::as_str);
        let url = escape(&safe_href(url.unwrap_or_default()));
        let mime_type = document.get("mimeType")?.as_str()?;
        if !mime_type.starts_with("image") {
            let name = escape_filled(document.get("filename"));
            return Some(format!(
                r#"<a{style} href="{url}" rel="noopener noreferrer">{name}</a>"#
            ));
        }
        let height = escape_filled(document.get("height"));
        let width = escape_filled(document.get("width"));
        let variants = document.get("variants").and_then(Value::as_object);
        let Some(variants) = variants.filter(|variants| !variants.is_empty()) else {
            return Some(format!(
                r#"
        <img{style}
          alt="{alt}"
          height="{height}"
          src="{url}"
          width="{width}"
        />
      "#
            ));
        };
        let mut sources = String::new();
        for variant in variants.values() {
            let part = |name: &str| variant.get(name).filter(|value| is_truthy(Some(value)));
            let parts = (
                part("width"),
                part("height"),
                part("mimeType"),
                part("filesize"),
                part("filename"),
                part("url"),
            );
            let (Some(width), Some(_), Some(kind), Some(_), Some(_), Some(url)) = parts else {
                continue;
            };
            let width = escape(&to_text(width));
            let url = escape(&to_text(url));
            let kind = escape(&to_text(kind));
            sources += &format!(
                r#"
        <source
          media="(max-width: {width}px)"
          srcset="{url}"
          type="{kind}"
        />
      "#
            );
        }
        Some(format!(
            r#"<picture{style}>{sources}
      <img
        alt="{alt}"
        height="{height}"
        src="{url}"
        width="{width}"
      />
    </picture>"#
        ))
    }
}
