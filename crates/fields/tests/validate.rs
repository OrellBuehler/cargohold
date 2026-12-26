use std::sync::Arc;

use async_trait::async_trait;
use cargohold::{
    Auth, BlocksFilter, Cms, Collection, Config, DataLoader, Document, DocumentRef, EntityConfig,
    Error, Field, FieldOperation, FilterOptions, FilterOptionsArgs, Find, Function, I18n,
    JsonSchema, Language, Load, LoginWithUsername, Memory, Page, PageInfo, Relation, Req,
    RequestOptions, Result, SelectFilterOptionsArgs, ValidateArgs, Validity, Value, array, blocks,
    checkbox, code, date, document, email, json, number, point, radio, relationship, select, start,
    text, textarea, upload,
};
use cargohold_fields::{validate, validate_password, validate_username};

const REQUIRED: &str = "validation:required";
const TOO_SHORT: &str = "validation:longerThanMin";
const TOO_LONG: &str = "validation:shorterThanMax";
const INVALID_SELECTION: &str = "validation:invalidSelection";

struct Shared;

#[async_trait]
impl DataLoader for Shared {
    async fn load(&self, _: &Req, _: Load) -> Result<Option<Document>> {
        Ok(None)
    }

    async fn find(&self, _: &Req, find: Find) -> Result<Page> {
        match find.collection.as_str() {
            "images" => Ok(Page {
                docs: vec![document! { "id": "shared-id" }],
                info: PageInfo::new(1, 0, 1),
            }),
            "broken" => Err(Error::internal("not reachable")),
            _ => panic!("{} must not be searched", find.collection),
        }
    }
}

struct App(Cms);

impl App {
    async fn new(users: Collection) -> Self {
        let id = |name: &str| Collection::new(name).field(text("id"));
        let config = [
            users,
            id("images"),
            id("videos"),
            id("broken"),
            Collection::new("numbers").field(number("id")),
        ]
        .into_iter()
        .fold(Config::new("secret", Memory), Config::collection);
        Self(start(config).await.unwrap())
    }

    fn args(
        &self,
        field: impl Into<Field>,
        value: Option<Value>,
        siblings: Document,
    ) -> ValidateArgs {
        let req = self.0.request(RequestOptions::default()).with(|parts| {
            parts.data_loader = Arc::new(Shared);
            parts.i18n = I18n {
                strings: Arc::new(Language {
                    translations: document! {
                        "validation": {
                            "greaterThanMax": "{{label}}: {{value}} > {{max}}",
                            "lessThanMin": "{{label}}: {{value}} < {{min}}",
                            "requiresAtLeast": "{{count}} {{label}}",
                            "requiresNoMoreThan": "at most {{count}} {{label}}",
                        }
                    },
                    ..Language::default()
                }),
                ..I18n::default()
            };
        });
        let users = self.0.config.collection("users").cloned();
        ValidateArgs {
            value,
            req,
            field: field.into(),
            entity: users.map(EntityConfig::Collection),
            id: None,
            operation: Some(FieldOperation::Create),
            event: None,
            override_access: false,
            path: Vec::new(),
            previous_value: None,
            preferences: None,
            data: Arc::default(),
            sibling_data: DocumentRef::from(siblings),
            block_data: None,
        }
    }

    async fn with(&self, field: impl Into<Field>, value: Value, siblings: Document) -> String {
        let args = self.args(field, Some(value), siblings);
        message(validate(args).await.unwrap())
    }

    async fn check(&self, field: impl Into<Field>, value: Value) -> String {
        self.with(field, value, Document::new()).await
    }

    async fn missing(&self, field: impl Into<Field>) -> String {
        let args = self.args(field, None, Document::new());
        message(validate(args).await.unwrap())
    }
}

fn message(validity: Validity) -> String {
    match validity {
        Validity::Valid => String::new(),
        Validity::Invalid(message) => message,
    }
}

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

#[test]
fn texts() {
    run(async {
        let app = App::new(Collection::new("users").auth(true)).await;
        let two_or_more = || text("a").has_many(true).min_rows(2);
        for (field, value, expected) in [
            (text("a"), json!("test"), ""),
            (text("a").max_length(5), json!("toolong"), TOO_LONG),
            (text("a").min_length(10), json!("short"), TOO_SHORT),
            (text("a").min_length(1), json!(""), TOO_SHORT),
            (text("a").min_length(1), json!(null), ""),
            (text("a").has_many(true), json!(["test"]), ""),
            (text("a").has_many(true).required(), json!(["test"]), ""),
            (
                text("a").has_many(true).required(),
                json!([]),
                "1 general:row",
            ),
            (
                text("a").has_many(true).max_length(2),
                json!(["ab", "abc"]),
                TOO_LONG,
            ),
            (text("a").has_many(true).required(), json!("0"), ""),
            (two_or_more(), json!("0"), "2 general:rows"),
            (two_or_more(), json!("3"), ""),
            (two_or_more(), json!("abc"), ""),
            (two_or_more(), json!(""), ""),
            (text("a").required(), json!({ "en": "text" }), ""),
            (text("a").required(), json!(null), REQUIRED),
            (text("a").required(), json!(""), REQUIRED),
            (text("a").max_length(2), json!("🦀"), ""),
            (text("a").max_length(1), json!("🦀"), TOO_LONG),
        ] {
            assert_eq!(app.check(field, value.clone()).await, expected, "{value}");
        }
        assert_eq!(app.missing(text("a")).await, "");
        assert_eq!(app.missing(text("a").min_length(10)).await, "");
        assert_eq!(app.missing(text("a").required()).await, REQUIRED);

        for (field, value, expected) in [
            (textarea("a"), json!("test"), ""),
            (textarea("a").required(), json!(""), REQUIRED),
            (textarea("a").max_length(5), json!("toolong"), TOO_LONG),
            (textarea("a").min_length(10), json!("short"), TOO_SHORT),
            (textarea("a").min_length(10), json!(""), ""),
        ] {
            assert_eq!(app.check(field, value.clone()).await, expected, "{value}");
        }
        assert_eq!(app.check(code("a").required(), json!("")).await, REQUIRED);
        assert_eq!(app.check(code("a"), json!("let a")).await, "");
    });
}

#[test]
fn logins() {
    run(async {
        let app = App::new(Collection::new("users").auth(true)).await;
        for (field, value, expected) in [
            (email("a").required(), "", REQUIRED),
            (email("a"), "", ""),
            (email("a"), "invalid-address", "validation:emailAddress"),
            (email("a"), "a..b@example.com", "validation:emailAddress"),
            (email("a"), "a@-example.com", "validation:emailAddress"),
            (email("a"), "user@example.com", ""),
            (email("a"), "first.last+tag@mail.example.com", ""),
        ] {
            assert_eq!(app.check(field, value.into()).await, expected, "{value}");
        }

        let password = |field, value: Option<&str>| {
            let args = app.args(field, value.map(Into::into), Document::new());
            message(validate_password(args))
        };
        assert_eq!(password(text("password"), Some("test")), "");
        assert_eq!(password(text("password"), Some("ab")), TOO_SHORT);
        assert_eq!(password(text("password").required(), None), REQUIRED);
        assert_eq!(
            password(text("password").max_length(5), Some("toolong")),
            TOO_LONG
        );

        for (needs_email, needs_username, email_value, username, email_error, username_error) in [
            (false, false, "", "", REQUIRED, REQUIRED),
            (false, false, "", "example", "", ""),
            (false, false, "user@example.com", "", "", ""),
            (
                false,
                false,
                "bad",
                "example",
                "validation:emailAddress",
                "",
            ),
            (true, false, "", "example", REQUIRED, ""),
            (false, true, "", "example", "", ""),
        ] {
            let login = LoginWithUsername {
                allow_email_login: true,
                require_email: needs_email,
                require_username: needs_username,
            };
            let users = Collection::new("users").auth(Auth::new().login_with_username(login));
            let app = App::new(users).await;
            let mut field = email("email");
            field.base.required = needs_email;
            let siblings = document! { "username": username, "email": email_value };
            let result = app.with(field, email_value.into(), siblings.clone()).await;
            assert_eq!(result, email_error, "{email_value} {username}");
            let args = app.args(text("username"), Some(username.into()), siblings);
            assert_eq!(message(validate_username(args)), username_error);
        }
    });
}

#[test]
fn numbers() {
    run(async {
        let app = App::new(Collection::new("users").auth(true)).await;
        let many = || number("a").has_many(true);
        for (field, value, expected) in [
            (number("a"), json!(1), ""),
            (number("a").required(), json!(0), ""),
            (number("a"), json!("test"), "validation:enterNumber"),
            (number("a"), json!("1.5"), ""),
            (number("a"), json!(""), ""),
            (number("a").required(), json!(""), REQUIRED),
            (number("a").min(2.5), json!(2.4), "general:value: 2.4 < 2.5"),
            (number("a").max(1.0), json!(1.25), "general:value: 1.25 > 1"),
            (many(), json!([1.25, 2.5]), ""),
            (
                many().min(3.0),
                json!([1.25, 2.5]),
                "general:value: 1.25 < 3",
            ),
            (
                many().max(2.0),
                json!([1.25, 2.5]),
                "general:value: 2.5 > 2",
            ),
            (many().min_rows(4), json!([1.25, 2.5]), "4 general:rows"),
            (
                many().max_rows(2),
                json!([1.25, 2.5, 3.5]),
                "at most 2 general:rows",
            ),
        ] {
            assert_eq!(app.check(field, value.clone()).await, expected, "{value}");
        }

        for (value, expected) in [
            (json!([0.1, 0.2]), ""),
            (json!(["0.1", "0.2"]), ""),
            (json!([]), ""),
            (json!([null, null]), ""),
            (json!(["bad", "input"]), "validation:invalidInput"),
            (json!([0.1]), "validation:invalidInput"),
            (json!("0"), "validation:invalidInput"),
            (json!("xy"), "validation:invalidInput"),
            (json!({ "0": 1 }), "validation:invalidInput"),
            (json!({}), ""),
            (json!(["180", "0"]), ""),
            (json!(["-180", "-90"]), ""),
            (json!(["-181", "0"]), "validation:longitudeOutOfBounds"),
            (json!(["181", "0"]), "validation:longitudeOutOfBounds"),
            (json!(["0", "-91"]), "validation:latitudeOutOfBounds"),
            (json!(["0", "91"]), "validation:latitudeOutOfBounds"),
        ] {
            assert_eq!(
                app.check(point("a"), value.clone()).await,
                expected,
                "{value}"
            );
        }
        let two = "validation:requiresTwoNumbers";
        assert_eq!(app.missing(point("a").required()).await, two);
        assert_eq!(app.check(point("a").required(), json!([])).await, two);
        assert_eq!(
            app.check(point("a").required(), json!(null)).await,
            REQUIRED
        );
        assert_eq!(app.missing(point("a")).await, "");
    });
}

#[test]
fn choices() {
    run(async {
        let app = App::new(Collection::new("users").auth(true)).await;
        let one = || select("a", ["one", "two", "three"]);
        let many = || one().has_many(true);
        let with_empty = || select("a", [("", "None"), ("option", "Option")]);
        let duplicates = "validation:invalidSelections \"one\", \"one\"";
        for (field, value, expected) in [
            (one(), json!("one"), ""),
            (one(), json!("bad"), INVALID_SELECTION),
            (one(), json!(null), ""),
            (one(), json!(""), INVALID_SELECTION),
            (one().required(), json!(null), REQUIRED),
            (many().required(), json!([]), REQUIRED),
            (many().required(), json!([""]), INVALID_SELECTION),
            (many().required(), json!(["one", "three"]), ""),
            (many(), json!(["three", "bad"]), INVALID_SELECTION),
            (many(), json!(["one", "two", "one"]), duplicates),
            (with_empty(), json!(""), ""),
            (with_empty().required(), json!(""), ""),
        ] {
            assert_eq!(app.check(field, value.clone()).await, expected, "{value}");
        }
        assert_eq!(app.missing(one()).await, "");
        assert_eq!(app.missing(one().required()).await, REQUIRED);
        let filtered = || {
            one().filter_options(|args: SelectFilterOptionsArgs| async move {
                let mut options = args.options;
                options.retain(|option| option.value() != "one");
                options
            })
        };
        assert_eq!(app.check(filtered(), json!("one")).await, INVALID_SELECTION);
        assert_eq!(app.check(filtered(), json!("two")).await, "");

        let choice = || radio("a", ["one", "two"]);
        assert_eq!(app.check(choice(), json!("one")).await, "");
        assert_eq!(app.check(choice(), json!("bad")).await, INVALID_SELECTION);
        assert_eq!(app.check(choice(), json!("")).await, "");
        assert_eq!(app.missing(choice().required()).await, REQUIRED);

        let wrong = "validation:trueOrFalse";
        assert_eq!(app.check(checkbox("a"), json!(false)).await, "");
        assert_eq!(app.check(checkbox("a"), json!("yes")).await, wrong);
        assert_eq!(app.missing(checkbox("a").required()).await, wrong);

        let invalid = "validation:notValidDate";
        assert_eq!(app.check(date("a"), json!("2024-02-29")).await, "");
        assert_eq!(app.check(date("a"), json!("soon")).await, invalid);
        assert_eq!(app.check(date("a").required(), json!("")).await, REQUIRED);
    });
}

#[test]
fn rows() {
    run(async {
        let app = App::new(Collection::new("users").auth(true)).await;
        let two = json!([{ "blockType": "one" }, { "blockType": "two" }]);
        let slugs = |slugs: &[&str]| {
            BlocksFilter::Slugs(slugs.iter().map(|slug| slug.to_string()).collect())
        };
        let function = |slugs: Option<&[&str]>| {
            let slugs: Option<Vec<String>> =
                slugs.map(|slugs| slugs.iter().map(|slug| slug.to_string()).collect());
            BlocksFilter::Function(Function::new(move |_: FilterOptionsArgs| slugs.clone()))
        };
        let invalid = "validation:invalidBlocks";
        for (field, expected) in [
            (blocks("a"), ""),
            (blocks("a").required(), ""),
            (blocks("a").min_rows(0), ""),
            (blocks("a").min_rows(2).max_rows(2), ""),
            (blocks("a").min_rows(3), "3 general:rows"),
            (blocks("a").max_rows(1), "at most 1 general:rows"),
            (blocks("a").min_rows(4).max_rows(1), "4 general:rows"),
            (blocks("a").filter_options(slugs(&["one", "two"])), ""),
            (blocks("a").filter_options(slugs(&["one"])), invalid),
            (blocks("a").filter_options(slugs(&[])), invalid),
            (blocks("a").filter_options(function(None)), ""),
            (
                blocks("a").filter_options(function(Some(&["one", "two"]))),
                "",
            ),
            (
                blocks("a").filter_options(function(Some(&["one"]))),
                invalid,
            ),
        ] {
            assert_eq!(app.check(field, two.clone()).await, expected);
        }
        let missing = "1 general:row";
        assert_eq!(app.check(blocks("a").required(), json!([])).await, missing);
        assert_eq!(app.missing(blocks("a").required()).await, missing);
        assert_eq!(app.missing(array("a").required()).await, missing);
        assert_eq!(app.missing(array("a").min_rows(2)).await, "");
        assert_eq!(
            app.check(array("a").min_rows(3), two).await,
            "3 general:rows"
        );
    });
}

#[test]
fn json_values() {
    run(async {
        let app = App::new(Collection::new("users").auth(true)).await;
        let schema = JsonSchema {
            file_match: vec!["a://b/foo.json".into()],
            uri: "a://b/foo.json".into(),
            schema: Some(json!({
                "type": "object",
                "required": ["name"],
                "properties": { "name": { "type": "string" } },
            })),
        };
        let field = || json("a").json_schema(schema.clone());
        assert_eq!(app.check(field(), json!({ "name": "Alice" })).await, "");
        assert!(
            app.check(field(), json!({ "name": 1 }))
                .await
                .contains("name")
        );
        assert_eq!(app.check(field(), json!(null)).await, "");
    });
}

#[test]
fn relations() {
    run(async {
        let app = App::new(Collection::new("users").auth(true)).await;
        let one = || relationship("a", "images");
        let many = || one().has_many(true);
        assert_eq!(app.missing(one().required()).await, REQUIRED);
        assert_eq!(app.check(many().required(), json!([])).await, REQUIRED);
        assert_eq!(app.check(one(), json!("a")).await, "");
        let few = app.check(many().min_rows(2), json!(["a"])).await;
        assert_eq!(few, "general:rows: 1 < 2");
        assert_eq!(app.check(many().min_rows(2), json!(["a", "b"])).await, "");
        let full = app.check(many().max_rows(2), json!(["a", "b", "c"])).await;
        assert_eq!(full, "general:rows: 3 > 2");
        let invalid = "This relationship field has the following invalid relationships:";
        assert_eq!(app.check(one(), json!(5)).await, format!("{invalid} 5 0"));
        let text_id = app.check(relationship("a", "numbers"), json!("x")).await;
        assert_eq!(text_id, format!("{invalid} x 0"));
        assert_eq!(app.check(relationship("a", "numbers"), json!(0)).await, "");

        let filter = || {
            FilterOptions::Function(Function::new(|args: FilterOptionsArgs| {
                args.relation_to.as_deref() != Some("videos")
            }))
        };
        let to = || Relation::from(["images", "videos", "broken"]);
        for link in [
            json!({ "value": "shared-id" }),
            json!({ "value": null }),
            json!({ "relationTo": "", "value": "shared-id" }),
        ] {
            let result = app.check(relationship("a", to()), link).await;
            assert_eq!(result, format!("{invalid} [object Object] 0"));
        }
        let relation: Field = relationship("a", to())
            .has_many(true)
            .filter_options(filter())
            .into();
        let file: Field = upload("a", to())
            .has_many(true)
            .filter_options(filter())
            .into();
        let allowed = json!({ "relationTo": "images", "value": "shared-id" });
        let rejected = json!({ "relationTo": "videos", "value": "shared-id" });
        let broken = json!({ "relationTo": "broken", "value": "shared-id" });
        for field in [relation, file] {
            assert_eq!(app.check(field.clone(), json!([allowed])).await, "");
            for rejected in [&rejected, &broken] {
                let expected = format!("validation:invalidSelections {rejected}, ");
                let result = app.check(field.clone(), json!([rejected])).await;
                assert_eq!(result, expected);
                let result = app.check(field.clone(), json!([allowed, rejected])).await;
                assert_eq!(result, expected);
            }
        }
    });
}

#[test]
fn own_rules_replace_the_default() {
    run(async {
        let app = App::new(Collection::new("users").auth(true)).await;
        let field = text("a").required().validate(|args: ValidateArgs| {
            match args.value.as_ref().and_then(Value::as_str) {
                Some("no") => Validity::from("Not this"),
                _ => Validity::Valid,
            }
        });
        assert_eq!(app.missing(field.clone()).await, "");
        assert_eq!(app.check(field, json!("no")).await, "Not this");
    });
}
