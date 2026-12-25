use cargohold::{Access, AccessArgs, Drafts, Error, Global, GlobalVersions, Result, text};

pub fn autosave_global() -> Global {
    Global::new("autosave-global")
        .read_access(autosave_global_read_access)
        .field(text("title").localized().required())
        .label("Autosave Global")
        .versions(
            GlobalVersions::new()
                .drafts(Drafts::new().autosave(true))
                .max(20),
        )
}

// Not ported yet: versions/globals/Autosave.ts:8
//
// ({ req: { user } }) => {
//   if (user) {
//     return true
//   }
//
//   return {
//     or: [
//       {
//         _status: {
//           equals: 'published',
//         },
//       },
//       {
//         _status: {
//           exists: false,
//         },
//       },
//     ],
//   }
// }
fn autosave_global_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("versions/globals/Autosave.ts:8"))
}
