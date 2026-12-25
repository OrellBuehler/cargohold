use cargohold::{
    AdminConfig, Auth, Block, Collection, CollectionAdmin, CollectionVersions, Config, Field,
    Global, GlobalVersions, I18n, Label, Labels, LoginWithUsername, PostProcessArgs, SyncFunction,
    TypescriptConfig, group, join, json, number, radio, relationship, rich_text,
    richtext::{blocks_feature, lexical, relationship_feature, upload_feature},
    select, text, unnamed_group, upload,
};

fn posts() -> Collection {
    Collection::new("posts")
        .versions(true)
        .field(text("text"))
        .field(rich_text("richText").required())
        .field(text("title"))
        .field(
            select(
                "selectField",
                [("option-1", "Option 1"), ("option-2", "Option 2")],
            )
            .required()
            .interface_name("MySelectOptions"),
        )
        .field(
            unnamed_group()
                .label("Unnamed Group")
                .field(text("insideUnnamedGroup")),
        )
        .field(group("namedGroup").field(text("insideNamedGroup")))
        .field(
            radio(
                "radioField",
                [("option-1", "Option 1"), ("option-2", "Option 2")],
            )
            .required()
            .interface_name("MyRadioOptions"),
        )
        .field(
            text("externalType").json_schema_override(
                |_| json!({ "$ref": "./test/types/schemas/custom-type.json" }),
            ),
        )
}

fn pages() -> Collection {
    Collection::new("pages")
        .field(text("title"))
        .field(relationship("category", "pages-categories"))
        .versions(false)
}

fn pages_categories() -> Collection {
    Collection::new("pages-categories")
        .field(text("title"))
        .field(join("relatedPages", "pages", "category"))
        .versions(false)
}

fn draft_posts() -> Collection {
    Collection::new("draft-posts")
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").required())
        .field(text("description").required())
}

fn media() -> Collection {
    Collection::new("media").upload(true).field(text("alt"))
}

fn gallery() -> Collection {
    Collection::new("gallery").upload(true).field(text("title"))
}

fn fallback_users() -> Collection {
    Collection::new("fallback-users")
        .auth(
            Auth::new()
                .login_with_username(LoginWithUsername {
                    allow_email_login: true,
                    require_email: false,
                    require_username: false,
                })
                .use_api_key(true)
                .verify(true),
        )
        .field(number("id"))
        .timestamps(false)
        .versions(false)
}

fn input_types() -> Collection {
    Collection::new("input-types")
        .field(text("title").required())
        .field(
            select("status", [("draft", "Draft"), ("published", "Published")])
                .default_value("draft")
                .required(),
        )
        .field(relationship("category", "pages-categories"))
        .field(relationship("categories", "pages-categories").has_many(true))
        .field(relationship("related", ["pages", "pages-categories"]))
        .field(upload("image", "media"))
        .field(
            rich_text("richText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.extend([
                    relationship_feature().into(),
                    blocks_feature().block(cta()).into(),
                ]);
                features
            })),
        )
        .field(text("computedTitle").virtual_field())
        .versions(false)
}

fn cta() -> Block {
    Block::new("cta").field(relationship("link", "pages"))
}

fn fields() -> Vec<Field> {
    vec![text("caption").into()]
}

fn fields_2() -> Vec<Field> {
    vec![text("altText").required().into()]
}

fn menu() -> Global {
    Global::new("menu")
        .versions(true)
        .field(text("text"))
        .field(rich_text("richText"))
}

fn settings() -> Global {
    Global::new("settings")
        .versions(GlobalVersions::new().drafts(true))
        .field(text("siteName"))
}

// Not ported yet: types/config.ts:292
//
// ({ compiledTypes }) => {
//   const genericType = `export type TestPluginGeneric<T> = { value: T };`
//   // Insert after banner comment
//   return compiledTypes.replace(/(\/\*[\s\S]*?\*\/\n)/, `$1\n${genericType}\n`)
// }
fn post_process(args: PostProcessArgs) -> String {
    args.compiled_types
}

// Not ported yet: types/config.ts:297
//
// ({ compiledTypes }) => {
//   // Second function adds another type after the first
//   return compiledTypes.replace(
//     'export type TestPluginGeneric<T>',
//     'export type SecondGeneric<K, V> = { key: K; value: V };\nexport type TestPluginGeneric<T>',
//   )
// }
fn post_process_2(args: PostProcessArgs) -> String {
    args.compiled_types
}

// Not ported yet: singular of a package
//
// ({t})=>t("general:user")
fn users_singular(_: I18n) -> String {
    String::new()
}

// Not ported yet: plural of a package
//
// ({t})=>t("general:users")
fn users_plural(_: I18n) -> String {
    String::new()
}

pub fn users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(Auth::new().token_expiration(7200))
        .labels(Labels::new(
            Label::new(users_singular),
            Label::new(users_plural),
        ))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .collection(posts())
        .collection(pages())
        .collection(pages_categories())
        .collection(draft_posts())
        .collection(media())
        .collection(gallery())
        .collection(fallback_users())
        .collection(input_types())
        .collection(users())
        .admin(AdminConfig::new().user("users"))
        .editor(lexical().features_with(|args| {
            let mut features = args.default_features;
            features.retain(|feature| feature.key() != "upload");
            features.push(
                upload_feature()
                    .collection("media", fields())
                    .collection("gallery", fields_2())
                    .into(),
            );
            features
        }))
        .global(menu())
        .global(settings())
        .typescript(
            TypescriptConfig::new()
                .generate_input_types(true)
                .output_file("payload-types.ts")
                .strict_draft_types(true)
                .post_process([
                    SyncFunction::new(post_process),
                    SyncFunction::new(post_process_2),
                ]),
        )
}
