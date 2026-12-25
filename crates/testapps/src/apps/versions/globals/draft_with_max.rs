use cargohold::{
    Access, AccessArgs, Error, Global, GlobalAdmin, GlobalVersions, Result, document, text,
};

pub fn draft_with_max_global() -> Global {
    Global::new("draft-with-max-global")
        .label("Draft with Max Global")
        .admin(GlobalAdmin::new().components(document! {
            "views": {
                "edit": {
                    "version": { "actions": ["/elements/GlobalVersionButton/index.js"] },
                    "versions": { "actions": ["/elements/GlobalVersionsButton/index.js"] },
                },
            },
        }))
        .versions(GlobalVersions::new().max(1).drafts(true))
        .read_access(draft_with_max_global_read_access)
        .field(text("title").required().localized())
}

// Not ported yet: versions/globals/DraftWithMax.ts:27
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
fn draft_with_max_global_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/globals/DraftWithMax.ts:27",
    ))
}
