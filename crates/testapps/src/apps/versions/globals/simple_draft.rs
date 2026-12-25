use cargohold::{
    Document, Error, FieldHookArgs, FieldHookOutput, Global, GlobalAfterChangeArgs,
    GlobalBeforeValidateArgs, GlobalVersions, Result, text,
};

pub fn simple_draft_global() -> Global {
    Global::new("simple-draft-global")
        .label("Simple Draft Global")
        .versions(GlobalVersions::new().drafts(true))
        .before_validate(simple_draft_global_before_validate)
        .before_change(simple_draft_global_before_change)
        .after_change(simple_draft_global_after_change)
        .field(
            text("title")
                .before_validate(title_before_validate)
                .before_change(title_before_change)
                .after_change(title_after_change)
                .required(),
        )
}

// Not ported yet: versions/globals/SimpleDraft.ts:14
//
// ({ context, draft }) => recordDraftHook({ context, draft, stage: 'global.beforeValidate' })
fn simple_draft_global_before_validate(_: GlobalBeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("versions/globals/SimpleDraft.ts:14"))
}

// Not ported yet: versions/globals/SimpleDraft.ts:17
//
// ({ context, draft }) => recordDraftHook({ context, draft, stage: 'global.beforeChange' })
fn simple_draft_global_before_change(_: GlobalBeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("versions/globals/SimpleDraft.ts:17"))
}

// Not ported yet: versions/globals/SimpleDraft.ts:20
//
// ({ context, draft }) => recordDraftHook({ context, draft, stage: 'global.afterChange' })
fn simple_draft_global_after_change(_: GlobalAfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("versions/globals/SimpleDraft.ts:20"))
}

// Not ported yet: versions/globals/SimpleDraft.ts:29
//
// ({ context, draft, value }) => {
//   recordDraftHook({ context, draft, stage: 'global.field.beforeValidate' })
//   return value
// }
fn title_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("versions/globals/SimpleDraft.ts:29"))
}

// Not ported yet: versions/globals/SimpleDraft.ts:35
//
// ({ context, draft, value }) => {
//   recordDraftHook({ context, draft, stage: 'global.field.beforeChange' })
//   return value
// }
fn title_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("versions/globals/SimpleDraft.ts:35"))
}

// Not ported yet: versions/globals/SimpleDraft.ts:41
//
// ({ context, draft, value }) => {
//   recordDraftHook({ context, draft, stage: 'global.field.afterChange' })
//   return value
// }
fn title_after_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("versions/globals/SimpleDraft.ts:41"))
}
