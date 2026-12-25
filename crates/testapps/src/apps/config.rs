use cargohold::{
    Block, Collection, Config, Cors, Endpoint, Error, Global, Labels, Origins, Req, Response,
    Result, TypescriptConfig, UrlArgs, blocks, document, text,
};

fn pages() -> Collection {
    Collection::new("pages")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .custom(document! { "externalLink": "https://foo.bar" })
        .endpoint(Endpoint::get("/hello", get_hello_handler).custom(
            document! { "examples": [{ "type": "response", "value": { "message": "hi" } }] },
        ))
        .frontend_url(pages_frontend_url)
        .field(text("title").custom(document! { "description": "The title of this page" }))
        .field(
            blocks("myBlocks")
                .block(block_one())
                .custom(document! { "description": "The blocks of this page" }),
        )
        .labels(Labels::new("", "Pages"))
        .versions(false)
}

// Not ported yet: config/config.ts:36
//
// () => {
//   return Response.json({ message: 'hi' })
// }
fn get_hello_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("config/config.ts:36"))
}

// Not ported yet: config/config.ts:43
//
// ({ doc }) => (doc.title ? `/pages/${doc.title}` : null)
fn pages_frontend_url(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented("config/config.ts:43"))
}

fn block_one() -> Block {
    Block::new("blockOne")
        .custom(document! { "description": "The blockOne of this page" })
        .field(text("blockOneField"))
        .field(text("blockTwoField"))
}

// Not ported yet: config/config.ts:93
//
// (req) => {
//   return Response.json(req.payload.config)
// }
fn get_config_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("config/config.ts:93"))
}

fn my_global() -> Global {
    Global::new("my-global")
        .custom(document! { "foo": "bar" })
        .endpoint(
            Endpoint::get("/greet", get_greet_handler).custom(
                document! { "params": [{ "name": "name", "type": "string", "in": "query" }] },
            ),
        )
        .frontend_url(|_| "https://my-website.com/")
        .field(text("title").custom(document! { "description": "The title of my global" }))
        .versions(false)
}

// Not ported yet: config/config.ts:107
//
// (req) => {
//   const sp = new URL(req.url).searchParams
//   return Response.json({ message: `Hi ${sp.get('name')}!` })
// }
fn get_greet_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("config/config.ts:107"))
}

// Not ported yet: cli, config/config.ts:16
pub fn config(config: Config) -> Config {
    config
        .collection(pages())
        .cors(Cors {
            origins: Origins::All,
            headers: vec!["x-custom-header".into()],
        })
        .custom(document! { "name": "Customer portal" })
        .endpoint(
            Endpoint::get("/config", get_config_handler)
                .custom(document! { "description": "Get the sanitized payload config" }),
        )
        .global(my_global())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
