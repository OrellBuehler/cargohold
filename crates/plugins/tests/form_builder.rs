use std::sync::{Arc, Mutex};

use cargohold::{
    Cms, Collection, Config, Create, Document, EmailAdapter, EmailMessage, Find, LocalApi, Memory,
    Result, UrlArgs, Value, document,
    js::{Js, Prop},
    json,
    plugins::form_builder::{BeforeEmailArgs, FormBuilderOptions, form_builder_plugin},
    richtext::lexical,
    start, text,
};

#[derive(Clone, Default)]
struct Outbox(Arc<Mutex<Vec<EmailMessage>>>);

#[async_trait::async_trait]
impl EmailAdapter for Outbox {
    fn name(&self) -> &str {
        "outbox"
    }

    fn default_from_address(&self) -> &str {
        "cms@example.com"
    }

    fn default_from_name(&self) -> &str {
        "CMS"
    }

    async fn send(&self, message: EmailMessage) -> Result<Value> {
        self.0.lock().unwrap().push(message);
        Ok(Value::Null)
    }
}

fn pages() -> Collection {
    Collection::new("pages")
        .field(text("slug"))
        .frontend_url(|args: UrlArgs| Some(format!("/{}", args.data.prop("slug").to_text())))
        .versions(false)
}

async fn create(cms: &Cms, collection: &str, data: Document) -> Document {
    let create = Create::new(collection, data).override_access(true);
    cms.create(create).await.unwrap()
}

fn rich_text(children: Value) -> Value {
    json!({ "root": {
        "type": "root", "direction": null, "format": "", "indent": 0, "version": 1,
        "children": [{
            "type": "paragraph", "children": children, "direction": null, "format": "",
            "indent": 0, "textFormat": 0, "version": 1,
        }],
    } })
}

fn words(text: &str) -> Value {
    json!({
        "type": "text", "text": text, "detail": 0, "format": 0, "mode": "normal", "style": "",
        "version": 1,
    })
}

fn sent_emails(options: FormBuilderOptions, email: Document) -> Vec<EmailMessage> {
    let outbox = Outbox::default();
    run(submit(options, email, outbox.clone()));
    std::mem::take(&mut outbox.0.lock().unwrap())
}

fn run<T>(future: impl Future<Output = T>) -> T {
    tokio::runtime::Runtime::new().unwrap().block_on(future)
}

async fn submit(options: FormBuilderOptions, email: Document, outbox: Outbox) -> Cms {
    let mut config = Config::new("secret", Memory)
        .collection(pages())
        .editor(lexical())
        .plugin(form_builder_plugin(options));
    config.settings.email = Some(outbox.into());
    config.settings.default_depth = 0;
    let cms = start(config).await.unwrap();

    let page = create(&cms, "pages", document! { "slug": "about" }).await;
    let link = json!({
        "type": "link", "children": [words("{{name}}")], "direction": null, "format": "",
        "indent": 0, "version": 3, "id": "507f1f77bcf86cd799439011",
        "fields": {
            "doc": { "relationTo": "pages", "value": page["id"] },
            "linkType": "internal",
            "newTab": false,
        },
    });
    let mut email = email;
    email.insert("message".into(), rich_text(json!([link])));
    let form = document! {
        "title": "Contact",
        "confirmationMessage": rich_text(json!([words("Thanks")])),
        "emails": [email],
        "fields": [{ "blockType": "text", "name": "name" }],
    };
    let form = create(&cms, "forms", form).await;
    let submission = document! {
        "form": form["id"],
        "submissionData": [
            { "field": "name", "value": "<Ann>" },
            { "field": "email", "value": "ann@example.com" },
        ],
    };
    create(&cms, "form-submissions", submission).await;
    cms
}

#[test]
fn a_submission_sends_the_emails_of_its_form() {
    let email = document! {
        "emailTo": "{{email}}",
        "emailFrom": "from@example.com",
        "subject": "From {{name}}",
    };
    let sent = sent_emails(FormBuilderOptions::new(), email);
    let [email] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(email.to, ["ann@example.com"]);
    assert_eq!(email.from.as_deref(), Some("from@example.com"));
    assert_eq!(email.reply_to.as_deref(), Some("from@example.com"));
    assert_eq!(email.subject.as_deref(), Some("From &lt;Ann&gt;"));
    assert_eq!(
        email.html.as_deref(),
        Some("<div><p><a href=\"/about\">&lt;Ann&gt;</a></p></div>")
    );
}

#[test]
fn emails_can_be_changed_before_they_are_sent() {
    let options = FormBuilderOptions::new().before_email(|args: BeforeEmailArgs| {
        let mut emails = args.emails;
        emails[0].subject = Some("changed".into());
        emails
    });
    let sent = sent_emails(options, document! { "subject": "New" });
    assert_eq!(sent[0].to, ["cms@example.com"]);
    assert_eq!(sent[0].subject.as_deref(), Some("changed"));
}

#[test]
fn only_admins_read_submissions_and_the_addresses_of_a_form() {
    run(async {
        let email = document! { "emailTo": "team@example.com", "subject": "New" };
        let cms = submit(FormBuilderOptions::new(), email, Outbox::default()).await;
        let forms = cms.find(Find::new("forms")).await.unwrap();
        assert_eq!(forms.docs[0].prop("title").to_text(), "Contact");
        assert_eq!(forms.docs[0].prop("emails").length(), Some(0));
        let submissions = cms.find(Find::new("form-submissions")).await;
        assert!(submissions.unwrap_err().is("Forbidden"));
    });
}
