use cargohold::{
    AfterChangeArgs, AfterDeleteArgs, BeforeChangeArgs, Collection, Document, Error, FieldHookArgs,
    FieldHookOutput, ReadHookArgs, Result, point,
};

pub fn transform_hooks() -> Collection {
    Collection::new("transforms")
        .read_access(|_| true)
        .create_access(|_| true)
        .delete_access(|_| true)
        .update_access(|_| true)
        .field(
            point("transform")
                .before_validate(transform_before_validate)
                .before_change(transform_before_change)
                .after_change(transform_after_change)
                .after_read(transform_after_read),
        )
        .field(
            point("localizedTransform")
                .localized()
                .before_validate(localized_transform_before_validate)
                .before_change(localized_transform_before_change)
                .after_change(localized_transform_after_change)
                .after_read(localized_transform_after_read),
        )
        .before_read(transforms_before_read)
        .before_change(transforms_before_change)
        .after_read(transforms_after_read)
        .after_change(transforms_after_change)
        .after_delete(transforms_after_delete)
        .versions(false)
}

// Not ported yet: hooks/collections/Transform/index.ts:26
//
// ({ value }) => validateFieldTransformAction('beforeValidate', value)
fn transform_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:26",
    ))
}

// Not ported yet: hooks/collections/Transform/index.ts:27
//
// ({ value }) => validateFieldTransformAction('beforeChange', value)
fn transform_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:27",
    ))
}

// Not ported yet: hooks/collections/Transform/index.ts:28
//
// ({ value }) => validateFieldTransformAction('afterChange', value)
fn transform_after_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:28",
    ))
}

// Not ported yet: hooks/collections/Transform/index.ts:29
//
// ({ value }) => validateFieldTransformAction('afterRead', value)
fn transform_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:29",
    ))
}

// Not ported yet: hooks/collections/Transform/index.ts:37
//
// ({ value }) => validateFieldTransformAction('beforeValidate', value)
fn localized_transform_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:37",
    ))
}

// Not ported yet: hooks/collections/Transform/index.ts:38
//
// ({ value }) => validateFieldTransformAction('beforeChange', value)
fn localized_transform_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:38",
    ))
}

// Not ported yet: hooks/collections/Transform/index.ts:39
//
// ({ value }) => validateFieldTransformAction('afterChange', value)
fn localized_transform_after_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:39",
    ))
}

// Not ported yet: hooks/collections/Transform/index.ts:40
//
// ({ value }) => validateFieldTransformAction('afterRead', value)
fn localized_transform_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:40",
    ))
}

// Not ported yet: hooks/collections/Transform/index.ts:45
//
// (operation) => operation.doc
fn transforms_before_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:45",
    ))
}

// Not ported yet: hooks/collections/Transform/index.ts:47
//
// (operation) => {
//   operation.data.beforeChange = !operation.data.location?.coordinates
//   return operation.data
// }
fn transforms_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:47",
    ))
}

// Not ported yet: hooks/collections/Transform/index.ts:53
//
// (operation) => {
//   const { doc } = operation
//   doc.afterReadHook = !doc.location?.coordinates
//   return doc
// }
fn transforms_after_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:53",
    ))
}

// Not ported yet: hooks/collections/Transform/index.ts:60
//
// (operation) => {
//   const { doc } = operation
//   doc.afterChangeHook = !doc.location?.coordinates
//   return doc
// }
fn transforms_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:60",
    ))
}

// Not ported yet: hooks/collections/Transform/index.ts:67
//
// (operation) => {
//   const { doc } = operation
//   operation.doc.afterDeleteHook = !doc.location?.coordinates
//   return doc
// }
fn transforms_after_delete(_: AfterDeleteArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/Transform/index.ts:67",
    ))
}
