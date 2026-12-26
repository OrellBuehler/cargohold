use oxc::ast::ast::Expression;

use super::{Kind, Result, Term, Translator, stop, values::Property, waits::WAITS_IN_CALLBACK};

impl<'a> Translator<'_, 'a> {
    pub fn converted_text(&mut self, name: &str, options: &Expression<'a>) -> Result<Option<Term>> {
        let Expression::ObjectExpression(options) = options.get_inner_expression() else {
            return stop("converts a rich text with computed options");
        };
        let is_html = matches!(name, "convertLexicalToHTML" | "convertLexicalToHTMLAsync");
        if !is_html && name != "convertLexicalToPlaintext" {
            return Ok(None);
        }
        let mut text = None;
        let mut fields = String::new();
        for option in self.properties(options)? {
            let Property::Value(key, value) = option else {
                return stop("converts a rich text with computed options");
            };
            match key.as_str() {
                "data" => {
                    let value = self.value(value)?;
                    text = Some(self.lent_option(&value)?);
                }
                "className" if is_html => {
                    let value = self.value(value)?;
                    fields.push_str(&format!("class_name: Some({}), ", self.text(&value)?));
                }
                "disableContainer" if is_html => {
                    let value = self.condition(value)?.into_code();
                    fields.push_str(&format!("disable_container: {value}, "));
                }
                _ => return stop(format!("converts a rich text with `{key}`")),
            }
        }
        let Some(text) = text else {
            return stop("converts a rich text without `data`");
        };
        let text = format!("{text}.unwrap_or(&Value::Null)");
        if !is_html {
            let code = format!("to_plaintext({text}, &PlaintextConverters::default())");
            return Ok(Some(Term::new(code, Kind::Text)));
        }
        if self.is_in_callback {
            return stop(WAITS_IN_CALLBACK);
        }
        let options = match fields.is_empty() {
            true => "HtmlOptions::default()".into(),
            false => format!("HtmlOptions {{ {fields}..HtmlOptions::default() }}"),
        };
        let code = format!("to_html({text}, {options}).await");
        Ok(Some(Term::new(code, Kind::Text)))
    }
}
