use cargohold::{
    FieldHookArgs, Global, GlobalAfterChangeArgs, GlobalBeforeValidateArgs, GlobalVersions, text,
};

use crate::apps::versions::draft_hook_calls::record_draft_hook;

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

fn simple_draft_global_before_validate(args: GlobalBeforeValidateArgs) {
    record_draft_hook(&args.req, args.draft, "global.beforeValidate");
}

fn simple_draft_global_before_change(args: GlobalBeforeValidateArgs) {
    record_draft_hook(&args.req, args.draft, "global.beforeChange");
}

fn simple_draft_global_after_change(args: GlobalAfterChangeArgs) {
    record_draft_hook(&args.req, args.draft, "global.afterChange");
}

fn title_before_validate(args: FieldHookArgs) {
    record_draft_hook(&args.req, args.draft, "global.field.beforeValidate");
}

fn title_before_change(args: FieldHookArgs) {
    record_draft_hook(&args.req, args.draft, "global.field.beforeChange");
}

fn title_after_change(args: FieldHookArgs) {
    record_draft_hook(&args.req, args.draft, "global.field.afterChange");
}
