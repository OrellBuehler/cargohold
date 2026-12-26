use std::sync::{Arc, Mutex};

use cargohold::{
    AfterChangeFields, AfterReadFields, BeforeChangeFields, BeforeDuplicateFields,
    BeforeValidateFields, Block, Cms, Collection, Config, Create, DefaultValue, Document,
    EntityConfig, Error, FallbackLocale, FieldAccessArgs, FieldAdmin, FieldHookArgs,
    FieldHookOutput, FieldOperation, LocalApi, Locale, Localization, Memory, Req, RequestOptions,
    Select, ValidateArgs, Validity, Value, array, blocks, checkbox, collapsible, document, group,
    json, number, point, relationship, row, start, tab, tabs, text,
};

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

struct Setup {
    cms: Cms,
    entity: EntityConfig,
}

impl Setup {
    async fn new(config: Config, collection: Collection) -> Self {
        let slug = collection.slug.clone();
        let collection = collection
            .authorship(false)
            .versions(false)
            .timestamps(false);
        let cms = start(config.collection(collection)).await.unwrap();
        let entity = EntityConfig::Collection(cms.collection(&slug).unwrap().clone());
        Self { cms, entity }
    }

    fn req(&self, locale: &str) -> Req {
        self.cms.request(RequestOptions {
            locale: Some(Locale::from(locale)),
            ..RequestOptions::default()
        })
    }

    fn incoming(&self, data: Document, doc: Option<Document>) -> BeforeValidateFields {
        BeforeValidateFields {
            entity: self.entity.clone(),
            id: None,
            data,
            operation: if doc.is_some() {
                FieldOperation::Update
            } else {
                FieldOperation::Create
            },
            doc: doc.map(Arc::new),
            doc_for_hooks: None,
            draft: false,
            override_access: false,
        }
    }

    fn change(&self, data: Document, stored: Document) -> BeforeChangeFields {
        BeforeChangeFields {
            entity: self.entity.clone(),
            id: None,
            data,
            operation: if stored.is_empty() {
                FieldOperation::Create
            } else {
                FieldOperation::Update
            },
            doc: Arc::new(stored.clone()),
            doc_with_locales: Arc::new(stored),
            draft: false,
            fields_to_validate: None,
            is_validation: false,
            override_access: false,
            skip_hooks: false,
            skip_validation: false,
        }
    }

    async fn validated(&self, data: Document, doc: Option<Document>) -> Document {
        let args = self.incoming(data, doc);
        let fields = &self.cms.operations.fields;
        let result = fields.before_validate(self.req("en"), args).await;
        result.unwrap().data
    }

    async fn changed(&self, locale: &str, data: Document, stored: Document) -> Document {
        let args = self.change(data, stored);
        let fields = &self.cms.operations.fields;
        let result = fields.before_change(self.req(locale), args).await;
        result.unwrap().data
    }

    async fn errors(&self, locale: &str, data: Document) -> Vec<(String, String)> {
        let args = self.change(data, Document::new());
        let fields = &self.cms.operations.fields;
        let error = fields.before_change(self.req(locale), args).await;
        let data = error.unwrap_err().data.clone().unwrap();
        let text = |error: &Value, key: &str| error[key].as_str().unwrap_or_default().to_string();
        data["errors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|error| (text(error, "path"), text(error, "label")))
            .collect()
    }

    async fn read(&self, locale: &str, args: AfterReadFields) -> Document {
        let args = AfterReadFields {
            locale: Some(Locale::from(locale)),
            fallback_locale: Some(FallbackLocale::Codes(vec!["en".into()])),
            ..args
        };
        let fields = &self.cms.operations.fields;
        fields.after_read(self.req(locale), args).await.unwrap()
    }

    fn found(&self, doc: Document) -> AfterReadFields {
        AfterReadFields::new(self.entity.clone(), doc)
    }
}

fn config() -> Config {
    let localization = Localization::new(["en".into(), "de".into()], "en");
    Config::new("secret", Memory).localization(localization)
}

fn upper(args: FieldHookArgs) -> FieldHookOutput {
    match args.value.as_ref().and_then(Value::as_str) {
        Some(value) => FieldHookOutput::value(value.to_uppercase()),
        None => FieldHookOutput::default(),
    }
}

#[test]
fn incoming_data_is_cleaned_and_filled() {
    run(async {
        let collection = Collection::new("posts")
            .field(text("title").before_validate(upper))
            .field(text("status").default_value("draft"))
            .field(
                text("now").default_value(DefaultValue::function(async |_| Some(json!("later")))),
            )
            .field(
                group("meta")
                    .field(checkbox("shown").default_value(false))
                    .field(text("note")),
            )
            .field(
                array("rows")
                    .field(text("name").default_value("row"))
                    .field(number("count")),
            )
            .field(
                blocks("layout")
                    .blocks([Block::new("cta").field(text("label").default_value("Go"))]),
            );
        let setup = Setup::new(config(), collection).await;

        let data = document! {
            "title": "hello",
            "meta.note": "a",
            "rows": [{ "count": "2" }, null, 3],
            "layout": [{ "blockType": "cta" }],
        };
        let data = setup.validated(data, None).await;
        assert_eq!(data["title"], "HELLO");
        assert_eq!(data["status"], "draft");
        assert_eq!(data["now"], "later");
        assert_eq!(data["meta"], json!({ "note": "a", "shown": false }));
        assert_eq!(data["rows"].as_array().unwrap().len(), 1);
        assert_eq!(
            (&data["rows"][0]["name"], &data["rows"][0]["count"]),
            (&json!("row"), &json!(2))
        );
        assert_eq!(data["layout"][0]["label"], "Go");

        let doc = document! {
            "title": "old",
            "status": "published",
            "meta": { "note": "old", "shown": true },
            "rows": [{ "id": "1", "name": "first", "count": 1 }],
        };
        let data = document! { "meta": { "note": null }, "rows": [{ "id": "1", "count": 5 }] };
        let data = setup.validated(data, Some(doc)).await;
        assert_eq!(data["title"], "OLD");
        assert_eq!(data["status"], "published");
        assert_eq!(data["meta"], json!({ "note": null, "shown": true }));
        assert_eq!(
            data["rows"],
            json!([{ "id": "1", "count": 5, "name": "first" }])
        );

        let doc = document! { "meta": { "note": "old", "shown": true } };
        let data = setup.validated(document! { "meta": [1] }, Some(doc)).await;
        assert_eq!(data["meta"], json!([1]));

        for (kind, name) in [
            (json!("none"), "none"),
            (json!([]), ""),
            (json!(["a", [null, 1]]), "a,,1"),
            (json!({}), "[object Object]"),
            (Value::Null, "{{block}}"),
        ] {
            let args = setup.incoming(document! { "layout": [{ "blockType": kind }] }, None);
            let fields = &setup.cms.operations.fields;
            let error = fields
                .before_validate(setup.req("en"), args)
                .await
                .unwrap_err();
            assert!(error.is("ValidationError"));
            let problem = &error.data.as_ref().unwrap()["errors"][0];
            assert_eq!(problem["path"], "layout.0.blockType");
            let message = format!("The block \"{name}\" is not allowed.");
            assert_eq!(problem["message"], message);
        }
    });
}

#[test]
fn related_ids_become_numbers() {
    run(async {
        let config = config().collection(Collection::new("cards").field(number("id")));
        let collection = Collection::new("posts").field(relationship("card", "cards"));
        let setup = Setup::new(config, collection).await;

        let data = setup.validated(document! { "card": "7" }, None).await;
        assert_eq!(data["card"], 7);
        let error = ("card".to_owned(), "Card".to_owned());
        let data = setup.validated(document! { "card": "x" }, None).await;
        assert_eq!(setup.errors("en", data).await, [error]);
    });
}

#[test]
fn refused_fields_fall_back() {
    run(async {
        let deny = |_: FieldAccessArgs| false;
        let collection = Collection::new("posts")
            .field(
                text("locked")
                    .create_access(deny)
                    .update_access(deny)
                    .default_value("safe"),
            )
            .field(
                group("meta")
                    .field(text("owner").update_access(|args: FieldAccessArgs| {
                        args.sibling_data
                            .is_some_and(|data| data.get("open") == Some(&json!(true)))
                    }))
                    .field(checkbox("open")),
            );
        let setup = Setup::new(config(), collection).await;
        let data = setup.validated(document! { "locked": "x" }, None).await;
        assert_eq!(data["locked"], "safe");

        let doc = document! { "locked": "old", "meta": { "owner": "a", "open": false } };
        let data = document! { "locked": "x", "meta": { "owner": "b" } };
        let args = setup.incoming(data, Some(doc.clone()));
        let fields = &setup.cms.operations.fields;
        let result = fields.before_validate(setup.req("en"), args).await.unwrap();
        assert_eq!(result.data["locked"], "old");
        assert_eq!(result.data["meta"]["owner"], "a");
        assert_eq!(result.denied, ["locked", "meta.owner"]);

        let data = document! { "meta": { "owner": "b", "open": true } };
        assert_eq!(setup.validated(data, Some(doc)).await["meta"]["owner"], "b");
    });
}

#[test]
fn hooks_see_and_change_their_neighbours() {
    run(async {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let collection = Collection::new("posts")
            .field(
                array("rows")
                    .field(text("first").before_change(|args: FieldHookArgs| {
                        FieldHookOutput::value("one")
                            .set_sibling("second", "from first")
                            .set("total", args.path.len())
                    }))
                    .field(text("second").before_change(move |args: FieldHookArgs| {
                        let path: Vec<_> = args.path.iter().map(ToString::to_string).collect();
                        let entry = (path.join("."), args.schema_path.join("."), args.value);
                        log.lock().unwrap().push(entry);
                        FieldHookOutput::default()
                    })),
            )
            .field(number("total"));
        let setup = Setup::new(config(), collection).await;
        let data = setup.changed("en", document! { "rows": [{ "id": "a" }] }, Document::new());
        let data = data.await;
        assert_eq!(
            data["rows"],
            json!([{ "id": "a", "second": "from first", "first": "one" }])
        );
        assert_eq!(data["total"], 3);
        let expected = (
            "rows.0.second".into(),
            "rows.second".into(),
            Some(json!("from first")),
        );
        assert_eq!(*seen.lock().unwrap(), [expected]);
    });
}

#[test]
fn locales_are_merged_and_picked() {
    run(async {
        let collection = Collection::new("posts")
            .field(text("title").localized())
            .field(number("count").localized())
            .field(group("meta").localized().field(text("note").localized()))
            .field(array("rows").field(text("name").localized()));
        let setup = Setup::new(config(), collection).await;

        let stored = document! {
            "title": { "en": "Hello", "de": "Hallo" },
            "meta": { "en": { "note": "a" } },
            "rows": [{ "id": "1", "name": { "en": "x" } }],
        };
        let data = document! {
            "title": "Servus",
            "meta": { "note": "b" },
            "rows": [{ "id": "1", "name": "y" }, { "id": "2", "name": "z" }],
        };
        let data = setup.changed("de", data, stored.clone()).await;
        assert_eq!(
            Value::from(data.clone()),
            json!({
                "title": { "en": "Hello", "de": "Servus" },
                "meta": { "en": { "note": "a" }, "de": { "note": "b" } },
                "rows": [
                    { "id": "1", "name": { "en": "x", "de": "y" } },
                    { "id": "2", "name": { "de": "z" } },
                ],
            })
        );
        let all = document! { "title": { "de": "Neu" } };
        let all = setup.changed("all", all, stored.clone()).await;
        assert_eq!(all["title"], json!({ "en": "Hello", "de": "Neu" }));

        let doc = document! {
            "title": { "en": "Hello", "de": "" },
            "count": { "en": 5, "de": 0 },
            "meta": { "en": { "note": "a" } },
            "rows": [{ "id": "1", "name": { "en": "x" } }],
        };
        let found = setup.read("de", setup.found(doc.clone())).await;
        assert_eq!(
            Value::from(found),
            json!({
                "title": "Hello",
                "count": 0,
                "meta": { "note": "a" },
                "rows": [{ "id": "1", "name": "x" }],
            })
        );
        let found = setup.read("all", setup.found(doc.clone())).await;
        assert_eq!(Value::from(found), Value::from(doc));
    });
}

#[test]
fn values_are_validated() {
    run(async {
        let condition =
            |args: cargohold::ConditionArgs| args.data.get("extra") == Some(&json!(true));
        let collection = Collection::new("posts")
            .field(text("title").required().localized())
            .field(checkbox("extra"))
            .field(
                group("details")
                    .admin(FieldAdmin::new().condition(condition))
                    .field(text("reason").required()),
            )
            .field(
                array("rows")
                    .label("Lines")
                    .field(row().field(text("name").required())),
            )
            .field(point("place"));
        let setup = Setup::new(config(), collection).await;

        let error = |path: &str, label: &str| (path.to_string(), label.to_string());
        let data = document! { "rows": [{ "name": "a" }, {}], "place": ["x", 2] };
        assert_eq!(
            setup.errors("en", data).await,
            [
                error("title", "Title"),
                error("place", "Place"),
                error("rows.1.name", "Lines 2 > Name"),
            ]
        );
        let data = document! { "title": "a", "extra": true, "rows": "x" };
        assert_eq!(
            setup.errors("en", data).await,
            [
                error("rows", "Lines"),
                error("details.reason", "Details > Reason")
            ]
        );
        let data = document! { "title": "a", "rows": null };
        setup.changed("en", data, Document::new()).await;
        let data = document! { "title": { "en": "a", "de": "" } };
        assert_eq!(
            setup.errors("all", data).await,
            [error("title", "Title (de)")]
        );

        let data = document! { "title": "a", "place": ["1.5", 2] };
        let data = setup.changed("en", data, Document::new()).await;
        assert_eq!(
            data["place"],
            json!({ "type": "Point", "coordinates": [1.5, 2] })
        );
        let data = document! { "title": "a", "place": [] };
        let data = setup.changed("en", data, Document::new()).await;
        assert_eq!(
            data["place"],
            json!({ "type": "Point", "coordinates": [null, null] })
        );
        let data = document! { "title": "a", "place": [null, null] };
        let data = setup.changed("en", data, Document::new()).await;
        assert_eq!(data["place"], Value::Null);

        let mut args = setup.change(document! { "deletedAt": "now" }, document! { "a": 1 });
        args.fields_to_validate = Some(vec!["deletedAt".into()]);
        let fields = &setup.cms.operations.fields;
        assert!(fields.before_change(setup.req("en"), args).await.is_ok());
    });
}

#[test]
fn hooks_inside_a_tab_run_before_later_fields_are_checked() {
    run(async {
        let title = text("title").before_change(|_| FieldHookOutput::default().set("log", "[]"));
        let collection = Collection::new("posts")
            .field(tabs().tab(tab("content").field(title)))
            .field(json("log"));
        let setup = Setup::new(config(), collection).await;
        let data = document! { "log": "not json" };
        let data = setup.changed("en", data, Document::new()).await;
        assert_eq!(data["log"], "[]");
    });
}

#[test]
fn hooks_after_a_change() {
    run(async {
        let log = Arc::new(Mutex::new(Vec::new()));
        let note = |name: &'static str| {
            let log = log.clone();
            move |args: FieldHookArgs| {
                let entry = (name, args.value.clone(), args.previous_value.clone());
                log.lock().unwrap().push(entry);
                upper(args)
            }
        };
        let collection = Collection::new("posts")
            .field(text("title").after_change(note("title")))
            .field(group("meta").field(text("note").after_change(note("note"))))
            .field(row().field(text("side").after_change(note("side"))))
            .field(
                tabs().tab(
                    tab("seo")
                        .after_change(|_| FieldHookOutput::default().set("seo.checked", true))
                        .field(checkbox("checked")),
                ),
            )
            .field(
                array("rows")
                    .field(text("name").after_change(note("name")))
                    .field(group("inner").field(text("deep").after_change(note("deep")))),
            );
        let setup = Setup::new(config(), collection).await;
        let doc = document! {
            "title": "b",
            "meta": { "note": "d" },
            "side": "f",
            "seo": { "checked": false },
            "rows": [{ "name": "h", "inner": { "deep": "j" } }],
        };
        let previous = document! {
            "title": "a",
            "meta": { "note": "c" },
            "side": "e",
            "rows": [{ "name": "g", "inner": { "deep": "i" } }],
        };
        let args = AfterChangeFields {
            entity: setup.entity.clone(),
            data: Arc::new(doc.clone()),
            doc,
            draft: false,
            operation: FieldOperation::Update,
            previous_doc: Arc::new(previous),
        };
        let fields = &setup.cms.operations.fields;
        let doc = fields.after_change(setup.req("en"), args).await.unwrap();
        assert_eq!(
            Value::from(doc),
            json!({
                "title": "B",
                "meta": { "note": "D" },
                "side": "f",
                "seo": { "checked": true },
                "rows": [{ "name": "h", "inner": { "deep": "J" } }],
            })
        );
        let log = log.lock().unwrap();
        for (name, value, previous) in [
            ("title", "b", "a"),
            ("note", "d", "c"),
            ("side", "f", "e"),
            ("name", "h", "g"),
        ] {
            assert!(
                log.contains(&(name, Some(json!(value)), Some(json!(previous)))),
                "{name}"
            );
        }
    });
}

#[test]
fn found_documents_are_shaped() {
    run(async {
        let collection = Collection::new("posts")
            .field(text("title").after_read(upper))
            .field(text("secret").hidden())
            .field(
                text("private")
                    .read_access(|_| false)
                    .default_value("never"),
            )
            .field(text("status").default_value("draft"))
            .field(point("place"))
            .field(tabs().tab(tab("seo").field(text("title").default_value("none"))))
            .field(array("rows").field(text("name")).field(text("note")))
            .field(collapsible("More").field(
                group("meta").field(text("note").after_read(|_| FieldHookOutput::value("filled"))),
            ));
        let setup = Setup::new(config(), collection).await;
        let doc = document! {
            "id": 1,
            "title": "a",
            "secret": "b",
            "private": "c",
            "place": { "type": "Point", "coordinates": [1, 2] },
            "rows": [{ "id": "1", "name": "x", "note": "y" }],
        };
        let found = setup.read("en", setup.found(doc.clone())).await;
        assert_eq!(
            Value::from(found),
            json!({
                "id": 1,
                "title": "A",
                "place": [1, 2],
                "rows": [{ "id": "1", "name": "x", "note": "y" }],
                "seo": { "title": "none" },
                "meta": { "note": "filled" },
                "status": "draft",
            })
        );

        let args = AfterReadFields {
            override_access: true,
            show_hidden_fields: true,
            select: Some(Arc::new(Select::include([
                "secret",
                "private",
                "rows.name",
            ]))),
            ..setup.found(doc.clone())
        };
        assert_eq!(
            Value::from(setup.read("en", args).await),
            json!({
                "id": 1,
                "secret": "b",
                "private": "c",
                "rows": [{ "id": "1", "name": "x" }],
            })
        );
        let args = AfterReadFields {
            select: Some(Arc::new(Select::exclude([
                "title", "rows", "seo", "place", "meta",
            ]))),
            ..setup.found(doc)
        };
        let found = setup.read("en", args).await;
        assert_eq!(Value::from(found), json!({ "id": 1, "status": "draft" }));
    });
}

#[test]
fn hooks_run_for_each_locale_of_a_duplicate() {
    run(async {
        let count = Arc::new(Mutex::new(0));
        let copy = move |args: FieldHookArgs| {
            *count.lock().unwrap() += 1;
            match args.value.as_ref().and_then(Value::as_str) {
                Some(value) => FieldHookOutput::value(format!("{value} {}", count.lock().unwrap())),
                None => FieldHookOutput::default(),
            }
        };
        let collection = Collection::new("posts")
            .field(text("title").localized().before_duplicate(copy.clone()))
            .field(text("slug").disable_duplicate())
            .field(
                array("rows")
                    .localized()
                    .field(text("name").localized().before_duplicate(copy)),
            );
        let setup = Setup::new(config(), collection).await;
        let args = BeforeDuplicateFields {
            entity: setup.entity.clone(),
            id: Some(1.into()),
            doc: document! {
                "title": { "en": "a", "de": "b" },
                "slug": "c",
                "rows": { "en": [{ "name": "d" }], "de": null },
            },
            override_access: false,
        };
        let fields = &setup.cms.operations.fields;
        let doc = fields
            .before_duplicate(setup.req("en"), args)
            .await
            .unwrap();
        assert_eq!(doc["title"], json!({ "en": "a 1", "de": "b 3" }));
        assert!(!doc.contains_key("slug"));
        assert_eq!(doc["rows"]["en"][0]["name"], "d 2");
    });
}

#[test]
fn an_error_in_a_hook_stops_the_step() {
    run(async {
        let fail =
            |_: FieldHookArgs| -> Result<FieldHookOutput, Error> { Err(Error::internal("No.")) };
        let collection = Collection::new("posts")
            .field(group("meta").field(text("title").before_validate(fail)));
        let setup = Setup::new(config(), collection).await;
        let error = setup
            .cms
            .create(Create::new("posts", Document::new()).override_access(true))
            .await
            .unwrap_err();
        assert_eq!(error.message, "No.");
    });
}

#[test]
fn a_list_in_place_of_a_group_hides_its_stored_fields() {
    run(async {
        let kind =
            text("kind").validate(|args: ValidateArgs| match args.sibling_data.get("name") {
                Some(_) => Validity::Invalid("A name needs a kind".into()),
                None => Validity::Valid,
            });
        let group = group("file").field(text("name")).field(kind);
        let setup = Setup::new(config(), Collection::new("posts").field(group)).await;
        let stored = document! { "file": { "name": "a.png" } };
        for (file, is_valid) in [(json!({}), false), (json!([]), true)] {
            let args = setup.change(document! { "file": file }, stored.clone());
            let fields = &setup.cms.operations.fields;
            let result = fields.before_change(setup.req("en"), args).await;
            assert_eq!(result.is_ok(), is_valid);
        }
    });
}
