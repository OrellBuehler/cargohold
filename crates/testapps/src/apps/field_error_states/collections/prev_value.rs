use cargohold::{Collection, CollectionAdmin, Error, Result, ValidateArgs, Validity, text};

pub fn prev_value() -> Collection {
    Collection::new("prev-value")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required().validate(title_validate))
        .field(text("description"))
        .versions(false)
}

// Not ported yet: field-error-states/collections/PrevValue/index.ts:17
//
// async (value, options) => {
//   if (options.operation === 'create') {
//     return true
//   }
//
//   const query = QueryString.stringify(
//     {
//       where: {
//         previousValueRelation: {
//           in: [options.id],
//         },
//       },
//     },
//     {
//       addQueryPrefix: true,
//     },
//   )
//
//   try {
//     const relatedDocs = await fetch(
//       `http://localhost:${process.env.PORT || 3000}/api/${collectionSlugs.prevValueRelation}${query}`,
//       {
//         credentials: 'include',
//         headers: {
//           'Content-Type': 'application/json',
//         },
//       },
//     ).then((res) => res.json())
//     if (relatedDocs.docs.length > 0 && value !== options.previousValue) {
//       console.log({
//         prev: options.previousValue,
//         value,
//       })
//       return 'Doc is being referenced, cannot change title'
//     }
//   } catch (e) {
//     console.log(e)
//   }
//
//   return true
// }
fn title_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "field-error-states/collections/PrevValue/index.ts:17",
    ))
}
