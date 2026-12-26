use cargohold_contracts::{EmailMessage, Value, json};

use crate::{Js, Listed, Prop};

pub fn addresses(value: impl Js) -> Vec<String> {
    let value = value.to_json().unwrap_or_default();
    match value.as_array() {
        Some(items) => items.iter().filter_map(address).collect(),
        None => address(&value).into_iter().collect(),
    }
}

fn address(value: &Value) -> Option<String> {
    let address = match value.as_object() {
        Some(_) => value.prop("address"),
        None => Some(value),
    };
    let address = address.filter(|address| address.is_truthy())?.to_text();
    Some(match value.prop("name").is_truthy() {
        true => format!("\"{}\" <{address}>", value.prop("name").to_text()),
        false => address,
    })
}

impl Listed for Vec<EmailMessage> {
    fn listed(&self) -> Value {
        let emails = self.iter().map(|email| {
            json!({
                "bcc": email.bcc.join(", "),
                "cc": email.cc.join(", "),
                "from": email.from,
                "html": email.html,
                "replyTo": email.reply_to,
                "subject": email.subject,
                "to": email.to.join(", "),
            })
        });
        emails.collect()
    }
}

pub fn emails_of(list: impl Js) -> Vec<EmailMessage> {
    let emails = list.list().into_iter().flatten();
    let emails = emails.map(|email| {
        let text = |name: &str| email.prop(name).string();
        EmailMessage {
            from: text("from"),
            to: addresses(email.prop("to")),
            cc: addresses(email.prop("cc")),
            bcc: addresses(email.prop("bcc")),
            reply_to: text("replyTo"),
            subject: text("subject"),
            html: text("html"),
            text: text("text"),
            ..EmailMessage::default()
        }
    });
    emails.collect()
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    #[test]
    fn emails_are_read_like_they_are_listed() {
        let email = EmailMessage {
            from: Some("a@b.ch".into()),
            to: vec!["c@d.ch".into()],
            subject: Some("Hello".into()),
            ..EmailMessage::default()
        };
        let emails = vec![email];
        assert_eq!(emails.listed()[0]["to"], "c@d.ch");
        assert_eq!(emails_of(emails.listed()), emails);
    }

    #[test]
    fn addresses_have_many_forms() {
        assert_eq!(addresses("a@b.ch"), ["a@b.ch"]);
        assert_eq!(addresses(None::<Value>), Vec::<String>::new());
        assert_eq!(
            addresses(json!(["a@b.ch", null, { "name": "A, B", "address": "c@d.ch" }])),
            ["a@b.ch", "\"A, B\" <c@d.ch>"]
        );
    }
}
