use cargohold::{
    Access, AccessArgs, Drafts, Error, Global, GlobalAdmin, GlobalVersions, Result, document, text,
};

pub fn draft_unlimited_global() -> Global {
    Global::new("draft-unlimited-global")
        .label("Draft Unlimited Global")
        .admin(
            GlobalAdmin::new()
                .preview(|_| "https://payloadcms.com")
                .components(document! {
                    "views": {
                        "edit": {
                            "version": { "actions": ["/elements/GlobalVersionButton/index.js"] },
                            "versions": { "actions": ["/elements/GlobalVersionsButton/index.js"] },
                        },
                    },
                }),
        )
        .versions(
            GlobalVersions::new()
                .max(0)
                .drafts(Drafts::new().schedule_publish(true)),
        )
        .read_access(draft_unlimited_global_read_access)
        .field(text("title").required().localized())
}

// Not ported yet: versions/globals/DraftUnlimited.ts:30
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
fn draft_unlimited_global_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/globals/DraftUnlimited.ts:30",
    ))
}
