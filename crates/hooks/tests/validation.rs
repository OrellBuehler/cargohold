use std::sync::Arc;

use cargohold::{
    BeforeChangeArgs, Cms, Collection, Config, Document, EntityConfig, FieldError, FieldOperation,
    Locale, Locales, Localization, Memory, Operation, Req, RequestOptions, Result, document, start,
    text,
};
use cargohold_hooks::{
    ValidateDocument, ValidateLocales, reject_write_in_validation, validate_document,
    validate_locales,
};

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

async fn setup(collection: Collection) -> (Cms, EntityConfig) {
    let config = Config::new("secret", Memory)
        .localization(Localization::new(["en".into(), "de".into()], "en"))
        .collection(collection.versions(false));
    let cms = start(config).await.unwrap();
    let entity = EntityConfig::Collection(cms.collection("posts").unwrap().clone());
    (cms, entity)
}

fn posts() -> Collection {
    Collection::new("posts")
        .field(text("title").localized().required())
        .field(text("slug").required())
}

fn request(cms: &Cms, locale: &str) -> Req {
    cms.request(RequestOptions {
        locale: Some(Locale::from(locale)),
        ..RequestOptions::default()
    })
}

async fn errors(
    entity: &EntityConfig,
    req: &Req,
    data: Document,
    locales: Option<Locales>,
    is_locale_keyed: bool,
) -> Result<Vec<FieldError>> {
    let args = ValidateLocales {
        entity: entity.clone(),
        data: Some(data),
        is_locale_keyed,
        locales,
        operation: FieldOperation::Validate,
    };
    let result = validate_locales(req, args, |req, data| {
        let entity = entity.clone();
        Box::pin(async move {
            let args = ValidateDocument {
                entity,
                id: None,
                data: data.unwrap_or_default(),
                original_doc: Arc::default(),
                doc_with_locales: Arc::default(),
                operation: FieldOperation::Validate,
                override_access: true,
                skip_hooks: false,
            };
            validate_document(&req, args).await
        })
    })
    .await?;
    assert_eq!(result.valid, result.errors.is_empty());
    Ok(result.errors)
}

fn places(errors: Vec<FieldError>) -> Vec<(String, Option<String>)> {
    let places = errors.into_iter().map(|error| (error.path, error.locale));
    places.collect()
}

fn all() -> Option<Locales> {
    Some(Locales(vec![Locale::All]))
}

#[test]
fn errors_name_their_locale_unless_every_locale_has_them() {
    run(async {
        let (cms, entity) = setup(posts()).await;
        let req = request(&cms, "en");

        let found = errors(&entity, &req, Document::new(), None, false);
        let en = Some("en".to_string());
        let de = Some("de".to_string());
        assert_eq!(
            places(found.await.unwrap()),
            [("title".into(), en.clone()), ("slug".into(), en.clone())]
        );

        let found = errors(&entity, &req, Document::new(), all(), false);
        assert_eq!(
            places(found.await.unwrap()),
            [
                ("title".into(), en),
                ("slug".into(), None),
                ("title".into(), de.clone())
            ]
        );

        let data = document! { "title": { "en": "Hello" }, "slug": "hello" };
        let found = errors(&entity, &req, data, all(), true);
        assert_eq!(places(found.await.unwrap()), [("title".into(), de)]);
    });
}

#[test]
fn unknown_locales_are_refused() {
    run(async {
        let (cms, entity) = setup(posts()).await;
        let req = request(&cms, "en");
        let locales = Some(Locales(vec![Locale::from("fr")]));
        let error = errors(&entity, &req, Document::new(), locales, false)
            .await
            .unwrap_err();
        assert_eq!(error.message, "Validation locale \"fr\" is not configured.");
    });
}

#[test]
fn hooks_of_a_validation_cannot_write_or_change_the_request() {
    run(async {
        let posts = posts().before_change(|args: BeforeChangeArgs| {
            assert_eq!(args.operation, Operation::Validate);
            assert!(reject_write_in_validation(&args.req).is_err());
            assert_eq!(args.req.context.get("from"), Some("caller".into()));
            args.req.context.set("from", "hook");
            let mut data = args.data;
            data.insert("title".into(), "Hello".into());
            data
        });
        let (cms, entity) = setup(posts).await;
        let req = request(&cms, "en");
        req.context.set("from", "caller");
        assert!(reject_write_in_validation(&req).is_ok());

        let data = document! { "slug": "hello" };
        let found = errors(&entity, &req, data, all(), false).await.unwrap();
        assert!(found.is_empty());
        assert_eq!(req.context.get("from"), Some("caller".into()));
    });
}
