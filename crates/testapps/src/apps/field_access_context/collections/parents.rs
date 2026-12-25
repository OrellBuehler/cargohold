use cargohold::{
    BeforeOperationArgs, Collection, Error, FieldHookArgs, FieldHookOutput, GraphqlCollection,
    OperationArgs, Result, group, json, number, relationship, text,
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

// Not ported yet: field-access-context/collections/Parents/index.ts:9
//
// ({ args, operation }) => {
//   if (operation === 'update') {
//     recordUpdateOperation({ slug: parentsSlug })
//   }
//   return args
// }
fn field_access_context_parents_before_operation(
    _: BeforeOperationArgs,
) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented(
        "field-access-context/collections/Parents/index.ts:9",
    ))
}

// Not ported yet: field-access-context/collections/Parents/index.ts:42
//
// ({ siblingData, value }) => {
//   if (value) {
//     siblingData.title = value
//   }
//   return value
// }
fn save_instruction_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "field-access-context/collections/Parents/index.ts:42",
    ))
}
