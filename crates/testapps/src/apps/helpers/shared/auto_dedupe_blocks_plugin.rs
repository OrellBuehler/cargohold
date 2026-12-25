use cargohold::{Config, Error, Result};

// Not ported yet: __helpers/shared/autoDedupeBlocksPlugin/index.ts:6
//
// (config: Config): Config => {
//   if (!args) {
//     args = {}
//   }
//   const { disabled = false, debug = false, silent = false } = args
//
//   if (disabled) {
//     return config
//   }
//
//   traverseFields({
//     config,
//     leavesFirst: true,
//     parentIsLocalized: false,
//     isTopLevel: true,
//     fields: [
//       ...(config.collections?.length
//         ? config.collections.map((collection) => collection.fields).flat()
//         : []),
//       ...(config.globals?.length ? config.globals.map((global) => global.fields).flat() : []),
//     ],
//     callback: ({ field }) => {
//       if (field.type === 'blocks') {
//         if (field?.blocks?.length) {
//           for (let i = 0; i < field.blocks.length; i++) {
//             const block = field.blocks[i]
//             if (!block || typeof block === 'string') {
//               continue
//             }
//             deduplicateBlock({ block, config, silent })
//             field.blocks[i] = block.slug as BlockSlug
//           }
//         }
//
//         if (debug && !silent) {
//           console.log('migrated field', field)
//         }
//       }
//     },
//   })
//   return config
// }
pub fn plugin(_: Config) -> Result<Config> {
    Err(Error::not_implemented(
        "__helpers/shared/autoDedupeBlocksPlugin/index.ts:6",
    ))
}
