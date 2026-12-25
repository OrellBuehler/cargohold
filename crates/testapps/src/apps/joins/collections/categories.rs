use cargohold::{
    Collection, CollectionAdmin, Error, FieldAdmin, FieldComponents, FieldHookArgs,
    FieldHookOutput, Result, checkbox, field, group, join, text,
};

pub fn categories() -> Collection {
    Collection::new("categories")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name"))
        .field(
            join("relatedPosts", "posts", "category")
                .label("Related Posts")
                .admin(
                    FieldAdmin::new()
                        .components(FieldComponents {
                            after_input: vec!["/components/AfterInput.js#AfterInput".into()],
                            before_input: vec!["/components/BeforeInput.js#BeforeInput".into()],
                            description: Some(
                                "/components/CustomDescription/index.js#FieldDescriptionComponent"
                                    .into(),
                            ),
                            ..FieldComponents::default()
                        })
                        .disable_row_types(false),
                )
                .default_sort("-title")
                .default_limit(5)
                .max_depth(1),
        )
        .field(
            join("noRowTypes", "posts", "category")
                .default_limit(5)
                .max_depth(1),
        )
        .field(
            join("hasManyPosts", "posts", "categories")
                .admin(FieldAdmin::new().description("Static Description")),
        )
        .field(join(
            "hasManyPostsLocalized",
            "posts",
            "categoriesLocalized",
        ))
        .field(join("hiddenPosts", "hidden-posts", "category"))
        .field(
            group("group")
                .field(
                    join("relatedPosts", "posts", "group.category")
                        .label("Related Posts (Group)")
                        .admin(
                            FieldAdmin::new()
                                .default_columns(["id", "createdAt", "title"])
                                .disable_row_types(false),
                        ),
                )
                .field(join("camelCasePosts", "posts", "group.camelCaseCategory")),
        )
        .field(join("arrayPosts", "posts", "array.category"))
        .field(join("arrayHasManyPosts", "posts", "arrayHasMany.category"))
        .field(join(
            "localizedArrayPosts",
            "posts",
            "localizedArray.category",
        ))
        .field(join("blocksPosts", "posts", "blocks.category"))
        .field(join("polymorphicJoin", ["posts", "versions"], "category"))
        .field(
            join(
                "polymorphicJoinNoRowTypes",
                ["posts", "versions"],
                "category",
            )
            .admin(FieldAdmin::new().disable_row_types(true)),
        )
        .field(join("polymorphic", "posts", "polymorphic"))
        .field(join("polymorphics", "posts", "polymorphics"))
        .field(join(
            "localizedPolymorphic",
            "posts",
            "localizedPolymorphic",
        ))
        .field(join(
            "localizedPolymorphics",
            "posts",
            "localizedPolymorphics",
        ))
        .field(join("singulars", "singular", "category"))
        .field(join("filtered", "posts", "category").filter(field("isFiltered").not_equals(true)))
        .field(join("inTab", "posts", "tab.category"))
        .field(
            join("joinWithError", "posts", "category")
                .before_validate(join_with_error_before_validate),
        )
        .field(checkbox("enableErrorOnJoin").default_value(false))
        .versions(false)
}

// Not ported yet: joins/collections/Categories.ts:207
//
// ({ data }) => {
//   if (data?.enableErrorOnJoin) {
//     throw new ValidationError({
//       collection: 'categories',
//       errors: [
//         {
//           message: 'enableErrorOnJoin is true',
//           path: 'joinWithError',
//         },
//       ],
//     })
//   }
// }
fn join_with_error_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "joins/collections/Categories.ts:207",
    ))
}
