use cargohold::{Cms, Collection, Config, Create, Document, LocalApi, Memory, start};

pub fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

pub async fn cms(collections: impl IntoIterator<Item = Collection>) -> Cms {
    let config = collections
        .into_iter()
        .fold(Config::new("secret", Memory), Config::collection);
    start(config).await.unwrap()
}

pub async fn create(cms: &Cms, collection: &str, data: Document) -> Document {
    let args = Create::new(collection, data).override_access(true);
    cms.create(args).await.unwrap()
}
