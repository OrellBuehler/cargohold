use cargohold::{Cms, Create, LocalApi, Result, document};

pub async fn seed(cms: Cms) -> Result<()> {
    cms.create(Create::new(
        "users",
        document! { "email": "dev@payloadcms.com", "password": "test" },
    ))
    .await?;
    cms.create(Create::new(
        "posts",
        document! {
            "content": "This is the content of the first post.",
            "title": "First Post",
        },
    ))
    .await?;
    Ok(())
}
