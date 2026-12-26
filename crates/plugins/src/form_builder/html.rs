use std::sync::LazyLock;

use cargohold_contracts::Value;
use cargohold_js::{Js, Pattern, Prop};
use indexmap::IndexMap;
use url::Url;

static VARIABLE: LazyLock<Pattern> = LazyLock::new(|| Pattern::known(r"\{\{(.+?)\}\}", "g"));
static PROTOCOL: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::known(r"^([a-z][a-z0-9+\-.]*):(?=.)", "i"));
const ALIGNMENTS: [&str; 6] = ["center", "end", "justify", "left", "right", "start"];

pub(super) struct Html<'a> {
    pub base_url: String,
    pub variables: Option<&'a [Value]>,
}

impl Html<'_> {
    pub fn convert(&self, data: Option<&Value>) -> String {
        self.children(data.prop("root"))
    }

    fn children(&self, parent: Option<&Value>) -> String {
        let nodes = parent.prop("children");
        let nodes = nodes.list().into_iter().flatten();
        nodes.map(|node| self.node(node, parent)).collect()
    }

    fn node(&self, node: &Value, parent: Option<&Value>) -> String {
        let children = || self.children(Some(node));
        match node.prop("type").to_text().as_str() {
            "autolink" | "link" => self.link(node),
            "heading" => {
                let tag = one_of(
                    node.prop("tag"),
                    &["h1", "h2", "h3", "h4", "h5", "h6"],
                    "h1",
                );
                format!("<{tag}{}>{}</{tag}>", style(node), children())
            }
            "linebreak" => "<br>".into(),
            "list" => {
                let tag = one_of(node.prop("tag"), &["ol", "ul"], "ul");
                let kinds = ["bullet", "check", "number"];
                let class = one_of(node.prop("listType"), &kinds, "bullet");
                format!("<{tag} class=\"{class}\">{}</{tag}>", children())
            }
            "listitem" => self.list_item(node, parent),
            "paragraph" => format!("<p>{}</p>", children()),
            "quote" => format!("<blockquote{}>{}</blockquote>", style(node), children()),
            "text" => self.text(node),
            _ => "<span>unknown node</span>".into(),
        }
    }

    fn link(&self, node: &Value) -> String {
        let fields = node.prop("fields");
        let mut href = match fields.prop("linkType").is("custom") {
            true => fields.prop("url").string().unwrap_or_default(),
            false => self.internal_href(fields.prop("doc").prop("frontendURL")),
        };
        if let Some(variables) = self.variables {
            href = replace_double_curlys(&href, variables);
        }
        let target = match fields.prop("newTab").is_truthy() {
            true => " rel=\"noopener noreferrer\" target=\"_blank\"",
            false => "",
        };
        let href = escape(&safe_url(&href));
        format!(
            "<a href=\"{href}\"{target}>{}</a>",
            self.children(Some(node))
        )
    }

    fn internal_href(&self, frontend_url: Option<&Value>) -> String {
        let Some(url) = frontend_url.and_then(Value::as_str) else {
            return String::new();
        };
        let base = Url::parse(&self.base_url).ok();
        match base.and_then(|base| base.join(url).ok()) {
            Some(url) => url.into(),
            None => url.into(),
        }
    }

    fn list_item(&self, node: &Value, parent: Option<&Value>) -> String {
        let without_variables = Html {
            base_url: self.base_url.clone(),
            variables: None,
        };
        let children = without_variables.children(Some(node));
        let value = match node.prop("value").to_number() {
            value if value.is_finite() => value,
            _ => 1.0,
        };
        if !parent.prop("listType").is("check") {
            return format!("<li value=\"{value}\">{children}</li>");
        }
        let checked = node.prop("checked").is_truthy();
        let class = match checked {
            true => "list-item-checkbox list-item-checkbox-checked",
            false => "list-item-checkbox list-item-checkbox-unchecked",
        };
        format!(
            "<li aria-checked=\"{checked}\" class=\"{class}\"\n          role=\"checkbox\"\n          \
             tabIndex=\"-1\"\n          value=\"{value}\"\n      >\n          {children}\n          </li>"
        )
    }

    fn text(&self, node: &Value) -> String {
        let mut text = escape(&node.prop("text").to_text());
        if let Some(variables) = self.variables {
            text = replace_double_curlys(&text, variables);
        }
        let format = node
            .prop("format")
            .and_then(Value::as_i64)
            .unwrap_or_default();
        let styles = [
            ("<strong>", "</strong>"),
            ("<em>", "</em>"),
            ("<span style=\"text-decoration: line-through\">", "</span>"),
            ("<span style=\"text-decoration: underline\">", "</span>"),
            ("<code>", "</code>"),
            ("<sub>", "</sub>"),
            ("<sup>", "</sup>"),
        ];
        for (bit, (start, end)) in styles.into_iter().enumerate() {
            if format & (1 << bit) != 0 {
                text = format!("{start}{text}{end}");
            }
        }
        text
    }
}

fn one_of<'a>(value: Option<&Value>, allowed: &[&'a str], other: &'a str) -> &'a str {
    let found = allowed.iter().find(|allowed| value.is(**allowed));
    found.copied().unwrap_or(other)
}

fn style(node: &Value) -> String {
    let mut styles = Vec::new();
    let format = one_of(node.prop("format"), &ALIGNMENTS, "");
    if !format.is_empty() {
        styles.push(format!("text-align: {format};"));
    }
    let indent = node.prop("indent").to_number();
    if indent > 0.0 {
        styles.push(format!("padding-inline-start: {}px;", indent * 40.0));
    }
    match styles.is_empty() {
        true => String::new(),
        false => format!(" style='{}'", styles.join(" ")),
    }
}

fn escape(text: &str) -> String {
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

fn safe_url(url: &str) -> String {
    let url = url.trimmed().unwrap_or_default();
    let url = url.replace(|letter: char| letter.is_ascii_control(), "");
    let is_local = ["#", "/", "./", "../"]
        .iter()
        .any(|start| url.starts_with(start));
    let protocol = url.found(&PROTOCOL).prop(1).lower_case();
    let is_safe = protocol
        .is_none_or(|protocol| ["http", "https", "mailto", "tel"].contains(&protocol.as_str()));
    if is_local || is_safe { url } else { "#".into() }
}

pub(super) fn replace_double_curlys(text: &str, variables: &[Value]) -> String {
    let pairs = || {
        variables.iter().map(|variable| {
            let value = variable.prop("value").to_text();
            (variable.prop("field").to_text(), escape(&value))
        })
    };
    let value_of = |name: &str| match name {
        "*" => {
            let lines = pairs().map(|(field, value)| format!("{} : {value}", escape(&field)));
            lines.collect::<Vec<_>>().join(" <br /> ")
        }
        "*:table" => {
            let rows = pairs().collect::<IndexMap<_, _>>().into_iter();
            let rows = rows.map(|(field, value)| {
                format!("<tr><td>{}</td><td>{value}</td></tr>", escape(&field))
            });
            format!("<table>{}</table>", rows.collect::<String>())
        }
        name if name.contains('*') => name.into(),
        name => {
            let found = pairs().find(|(field, _)| field == name);
            found.map_or_else(|| name.into(), |(_, value)| value)
        }
    };
    let replaced = text.replaced_with(&*VARIABLE, |found| {
        value_of(found.group(1).unwrap_or_default())
    });
    replaced.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    fn convert(base_url: &str, variables: Option<&[Value]>, node: Value) -> String {
        let html = Html {
            base_url: base_url.into(),
            variables,
        };
        html.convert(Some(&json!({ "root": { "children": [node] } })))
    }

    fn link(fields: Value) -> Value {
        json!({ "type": "link", "children": [{ "type": "text", "text": "x" }], "fields": fields })
    }

    #[test]
    fn variables_are_replaced_and_escaped() {
        let variables = [
            json!({ "field": "name", "value": "\"<b>" }),
            json!({ "field": "<i>", "value": "one" }),
        ];
        let replaced = |text| replace_double_curlys(text, &variables);
        assert_eq!(replaced("Hello {{name}}!"), "Hello &quot;&lt;b&gt;!");
        assert_eq!(replaced("{{other}} {{a*}} {{}}"), "other a* {{}}");
        assert_eq!(
            replaced("{{*}}"),
            "name : &quot;&lt;b&gt; <br /> &lt;i&gt; : one"
        );
        assert_eq!(
            replaced("{{*:table}}"),
            "<table><tr><td>name</td><td>&quot;&lt;b&gt;</td></tr>\
             <tr><td>&lt;i&gt;</td><td>one</td></tr></table>"
        );
    }

    #[test]
    fn nodes_become_html() {
        let variables = [json!({ "field": "name", "value": "Ann" })];
        let paragraph = json!({ "type": "paragraph", "children": [
            { "type": "text", "text": "<{{name}}>", "format": 3 },
            { "type": "linebreak" },
            { "type": "other" },
        ] });
        assert_eq!(
            convert("", Some(&variables), paragraph),
            "<p><em><strong>&lt;Ann&gt;</strong></em><br><span>unknown node</span></p>"
        );
        let heading =
            json!({ "type": "heading", "tag": "script", "format": "center", "indent": 1 });
        assert_eq!(
            convert("", None, heading),
            "<h1 style='text-align: center; padding-inline-start: 40px;'></h1>"
        );
        let item = json!({ "type": "listitem", "value": 2, "children": [
            { "type": "text", "text": "{{name}}" },
        ] });
        let list = json!({ "type": "list", "tag": "ol", "listType": "number", "children": [item] });
        assert_eq!(
            convert("", Some(&variables), list),
            "<ol class=\"number\"><li value=\"2\">{{name}}</li></ol>"
        );
    }

    #[test]
    fn links_are_safe() {
        let custom = |url: &str| {
            let fields = json!({ "linkType": "custom", "newTab": false, "url": url });
            convert("", None, link(fields))
        };
        assert_eq!(custom("/contact"), "<a href=\"/contact\">x</a>");
        assert_eq!(custom("mailto:a@b.c"), "<a href=\"mailto:a@b.c\">x</a>");
        assert_eq!(custom("java\nscript:alert(1)"), "<a href=\"#\">x</a>");
        assert_eq!(custom("data:text/html,x"), "<a href=\"#\">x</a>");
        assert_eq!(
            custom("\"><img>"),
            "<a href=\"&quot;&gt;&lt;img&gt;\">x</a>"
        );

        let internal = |base_url: &str, url: &str| {
            let doc = json!({ "relationTo": "posts", "frontendURL": url });
            let fields = json!({ "linkType": "internal", "newTab": true, "doc": doc });
            convert(base_url, None, link(fields))
        };
        let attributes = "rel=\"noopener noreferrer\" target=\"_blank\"";
        assert_eq!(
            internal("https://example.com", "/posts/a"),
            format!("<a href=\"https://example.com/posts/a\" {attributes}>x</a>")
        );
        assert_eq!(
            internal("https://example.com", "https://other.com/a"),
            format!("<a href=\"https://other.com/a\" {attributes}>x</a>")
        );
        assert_eq!(
            internal("", "/posts/a"),
            format!("<a href=\"/posts/a\" {attributes}>x</a>")
        );
    }
}
