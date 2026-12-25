use cargohold::{Collection, Config, Error, Plugin, Result, TypescriptConfig};

fn users() -> Collection {
    Collection::new("users").auth(true).versions(false)
}

// Not ported yet: plugins/config.ts:102
//
// (config) => ({
//   ...config,
//   collections: [
//     ...(config.collections || []),
//     {
//       slug: pagesSlug,
//       fields: [
//         {
//           name: 'title',
//           type: 'text',
//         },
//       ],
//       versions: false,
//     },
//   ],
// })
fn plugin(_: Config) -> Result<Config> {
    Err(Error::not_implemented("plugins/config.ts:102"))
}

// Not ported yet: plugins, plugins/config.ts:101
pub fn config(config: Config) -> Config {
    config
        .collection(users())
        .plugin(Plugin::new(plugin))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
