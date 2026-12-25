use cargohold::{
    BeforeOperationArgs, Collection, FieldHookArgs, FieldHookOutput, GraphqlCollection,
    OperationArgs, group, json, number, relationship, text,
};

use crate::apps::field_access_context::shared;

pub fn parents() -> Collection {
    Collection::new("field-access-context-parents")
        .before_operation(field_access_context_parents_before_operation)
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .graphql(GraphqlCollection {
            plural_name: Some("FieldAccessContextParents".into()),
            singular_name: Some("FieldAccessContextParent".into()),
            ..GraphqlCollection::default()
        })
        .field(number("count"))
        .field(json("metadata"))
        .field(
            text("saveInstruction")
                .virtual_field()
                .before_change(save_instruction_before_change),
        )
        .field(group("nested").field(text("note")))
        .field(text("title"))
        .field(text("accessCreateProbe").create_access(shared::access_create_probe_create_access))
        .field(text("accessReadProbe").read_access(shared::access_create_probe_create_access))
        .field(text("accessUpdateProbe").update_access(shared::access_create_probe_create_access))
        .field(text("distinctProbe").read_access(shared::access_create_probe_create_access))
        .field(text("permissionsProbe").read_access(shared::access_create_probe_create_access))
        .field(relationship("child", "field-access-context-children"))
}

fn field_access_context_parents_before_operation(args: BeforeOperationArgs) -> OperationArgs {
    args.args
}

fn save_instruction_before_change(args: FieldHookArgs) -> FieldHookOutput {
    let Some(value) = args.value else {
        return FieldHookOutput::default();
    };
    let output = FieldHookOutput::value(value.clone());
    match value.as_str() {
        None | Some("") => output,
        Some(_) => output.set_sibling("title", value),
    }
}
