use cargohold::{Config, Endpoint, Error, Localization, Req, Response, Result, TypescriptConfig};

use crate::apps::sort::collections::{
    default_sort, drafts, localized, non_unique_sort, orderable, orderable_join, posts,
};

// Not ported yet: sort/config.ts:37
//
// async (req) => {
//   await seedSortable(req.payload)
//
//   return new Response(JSON.stringify({ success: true }), {
//     headers: { 'Content-Type': 'application/json' },
//     status: 200,
//   })
// }
fn post_seed_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("sort/config.ts:37"))
}

pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts_collection())
        .collection(drafts::drafts_collection())
        .collection(default_sort::default_sort_collection())
        .collection(non_unique_sort::non_unique_sort_collection())
        .collection(localized::localized_collection())
        .collection(orderable::orderable_collection())
        .collection(orderable_join::orderable_join_collection())
        .cors(["http://localhost:3000", "http://localhost:3001"])
        .endpoint(Endpoint::post("/seed", post_seed_handler))
        .localization(Localization::new(vec!["en".into(), "nb".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
