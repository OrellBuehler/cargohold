use cargohold::{
    Collection, Config, Document, DocumentExt, Global, Memory, RequestOptions, Start, UrlArgs,
    document, frontend_url, global_frontend_url, start_with, text,
};

fn page_url(args: UrlArgs) -> Option<String> {
    args.data
        .text("title")
        .map(|title| format!("/pages/{title}"))
}

#[tokio::test]
async fn documents_and_globals_have_an_address_on_the_website() {
    let config = Config::new("secret", Memory)
        .collection(Collection::new("users").auth(true))
        .collection(
            Collection::new("pages")
                .field(text("title"))
                .frontend_url(page_url),
        )
        .global(Global::new("my-global").frontend_url(|_| "https://my-website.com/".to_owned()));
    let cms = start_with(config, Start::Command).await.unwrap();
    let req = cms.request(RequestOptions::default());
    let url = frontend_url(&req, "pages", document! { "title": "hello" });
    assert_eq!(url.await.unwrap().as_deref(), Some("/pages/hello"));
    let url = frontend_url(&req, "pages", Document::new());
    assert_eq!(url.await.unwrap(), None);
    let url = frontend_url(&req, "users", Document::new());
    assert_eq!(url.await.unwrap(), None);
    let url = global_frontend_url(&req, "my-global", Document::new());
    assert_eq!(
        url.await.unwrap().as_deref(),
        Some("https://my-website.com/")
    );
}
