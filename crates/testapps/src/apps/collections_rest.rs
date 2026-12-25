use cargohold::{
    AfterDeleteArgs, BeforeChangeArgs, Block, Body, Collection, Config, Document, EmailMessage,
    Endpoint, Error, FieldHookArgs, Req, Response, Result, Value, array, blocks, checkbox,
    collapsible, group, json, json_response, number, point, relationship, row, tabs, text,
    unnamed_tab,
};
use http::{HeaderValue, Method, StatusCode, header::CONTENT_TYPE};

const METHODS: [Method; 5] = [
    Method::GET,
    Method::DELETE,
    Method::PATCH,
    Method::POST,
    Method::PUT,
];

pub fn config(mut config: Config) -> Config {
    let limits = json!({ "fieldSize": 2 * 1024 * 1024 });
    config.settings.body_parser.insert("limits".into(), limits);
    let config = config
        .collection(update_shapes())
        .collection(posts())
        .collection(open("point").field(point("point")))
        .collection(open("relation").field(text("name")))
        .collection(
            open("dummy")
                .field(text("title"))
                .field(text("name").read_access(|_| false)),
        )
        .collection(
            open("custom-id")
                .field(text("id"))
                .field(row().field(text("name"))),
        )
        .collection(
            open("custom-id-number")
                .field(number("id"))
                .field(text("name")),
        )
        .collection(error_on_hooks())
        .collection(
            METHODS
                .into_iter()
                .map(method_test)
                .fold(plain("endpoints"), Collection::endpoint),
        )
        .collection(
            plain("disabled-bulk-edit-docs")
                .disable_bulk_edit(true)
                .field(text("text")),
        )
        .collection(
            plain("disabled-bulk-delete-docs")
                .disable_bulk_delete(true)
                .field(text("text")),
        )
        .collection(plain("large-documents").field(array("array").field(text("text"))))
        .endpoint(Endpoint::get("/send-test-email", send_test_email))
        .endpoint(Endpoint::get("/internal-error-here", |_| {
            Err::<Response, _>(
                Error::internal("Lost connection to the Pentagon. Secret data: ******")
                    .with_name("Error"),
            )
        }))
        .endpoint(Endpoint::get("/api-error-here", |_| {
            Err::<Response, _>(Error::internal(
                "Connected to the Pentagon. Secret data: ******",
            ))
        }));
    METHODS
        .into_iter()
        .map(method_test)
        .fold(config, Config::endpoint)
}

fn plain(slug: &str) -> Collection {
    Collection::new(slug).versions(false)
}

fn open(slug: &str) -> Collection {
    plain(slug)
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
}

fn update_shapes() -> Collection {
    let public = || text("publicField");
    let restricted = || text("restrictedField").update_access(|_| false);
    open("update-shapes")
        .drafts(true)
        .field(array("items").field(public()).field(restricted()))
        .field(
            blocks("content").block(
                Block::new("update-shape-block")
                    .field(public())
                    .field(restricted()),
            ),
        )
        .field(number("number"))
        .field(number("numbers").has_many(true))
        .field(relationship("relations", "relation").has_many(true))
        .field(relationship("polymorphicRelations", ["relation", "posts"]).has_many(true))
        .field(
            relationship("hookedPolymorphicRelations", ["relation", "posts"])
                .has_many(true)
                .before_change(add_operator),
        )
}

fn add_operator(args: FieldHookArgs) -> Option<Value> {
    let mut value = args.value?;
    let pushed = value.clone();
    if let Some(link) = value.as_object_mut() {
        link.insert("$push".into(), pushed);
    }
    Some(value)
}

fn posts() -> Collection {
    open("posts")
        .authorship(false)
        .field(text("title"))
        .field(text("description"))
        .field(number("number"))
        .field(text("fakeLocalization").localized())
        .field(relationship("relationField", "relation"))
        .field(relationship("relationHasManyField", "relation").has_many(true))
        .field(relationship(
            "relationMultiRelationTo",
            ["relation", "dummy"],
        ))
        .field(relationship("relationMultiRelationToHasMany", ["relation", "dummy"]).has_many(true))
        .field(text("restrictedField").read_access(|_| false))
        .field(tabs().tab(d1()))
}

fn d1() -> cargohold::Field {
    let d3 = group("D3").field(row().field(collapsible("Collapsible2").field(text("D4"))));
    let inner = tabs().tab(unnamed_tab("Tab1").field(d3));
    let d2 = group("D2").field(row().field(collapsible("Collapsible2").field(inner)));
    cargohold::tab("D1").label("Tab1").field(d2).into()
}

fn error_on_hooks() -> Collection {
    let is_set = |doc: &Document, name: &str| doc.get(name) == Some(&true.into());
    open("error-on-hooks")
        .field(text("text"))
        .field(checkbox("errorBeforeChange"))
        .field(checkbox("errorAfterDelete"))
        .after_delete(move |args: AfterDeleteArgs| {
            if is_set(&args.doc, "errorAfterDelete") {
                return Err(thrown("Error After Delete Thrown"));
            }
            Ok(())
        })
        .before_change(move |args: BeforeChangeArgs| {
            let original = args.original_doc.unwrap_or_default();
            if is_set(&original, "errorBeforeChange") {
                return Err(thrown("Error Before Change Thrown"));
            }
            Ok(())
        })
}

fn thrown(message: &str) -> Error {
    Error::internal(message).with_name("Error")
}

fn method_test(method: Method) -> Endpoint {
    let name = method.as_str().to_lowercase();
    let body = format!("{name} response");
    Endpoint::new(method, format!("/{name}-test"), move |_| {
        let mut response = Response::new(Body::from(body.clone()));
        response.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_static("text/plain;charset=UTF-8"),
        );
        response
    })
}

async fn send_test_email(req: Req) -> Result<Response> {
    let email = req
        .cms
        .email
        .as_ref()
        .ok_or_else(|| Error::not_implemented("sending email"))?;
    email
        .send(
            EmailMessage::new()
                .from("dev@payloadcms.com")
                .html("This is a test email.")
                .subject("Test Email")
                .to(["dev@payloadcms.com"]),
        )
        .await?;
    json_response(StatusCode::OK, &json!({ "message": "Email sent" }))
}
