use cargohold::{
    Access, AccessArgs, AdminConfig, Authorship, Collection, CollectionVersions, Config,
    DisabledIn, Error, FieldAccessArgs, FieldAdmin, FieldHookArgs, FieldHookOutput, Global,
    GlobalVersions, Result, TypescriptConfig, group, relationship, text,
};

fn users() -> Collection {
    Collection::new("users")
        .read_access(users_read_access)
        .auth(true)
        .versions(false)
}

// Not ported yet: authorship/config.ts:65
//
// ({ req: { user } }) => (user ? { id: { equals: user.id } } : false)
fn users_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("authorship/config.ts:65"))
}

fn admins() -> Collection {
    Collection::new("admins").auth(true).versions(false)
}

fn posts() -> Collection {
    Collection::new("posts")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
}

fn draft_posts() -> Collection {
    Collection::new("draft-posts")
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

fn no_authorship() -> Collection {
    Collection::new("no-authorship")
        .authorship(false)
        .field(text("title"))
}

fn created_only() -> Collection {
    Collection::new("created-only")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .authorship(Authorship {
            updated_by: false,
            ..Authorship::default()
        })
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

fn updated_only() -> Collection {
    Collection::new("updated-only")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .authorship(Authorship {
            created_by: false,
            ..Authorship::default()
        })
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: create of a package
//
// ()=>false
fn created_by_create_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("create of a package"))
}

// Not ported yet: update of a package
//
// ()=>false
fn created_by_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("update of a package"))
}

// Not ported yet: setCreatedBy of a package
//
// ({collection,context,data,operation,overrideAccess,previousValue,req})=>{const isFirstWrite=operation==="create"||(operation==="validate"||!collection)&&isNewDoc(context);if(!isFirstWrite){return previousValue}if(overrideAccess&&wasAuthorshipSubmitted("createdBy",context)){return data?.createdBy}return userToRelation(req)??previousValue}
pub fn created_by_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("setCreatedBy of a package"))
}

// Not ported yet: clearCreatedByOnDuplicate of a package
//
// ({siblingData})=>{delete siblingData.createdBy}
pub fn created_by_before_duplicate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "clearCreatedByOnDuplicate of a package",
    ))
}

// Not ported yet:  of a package
//
// ({context,siblingData})=>{const submitted=getSubmittedAuthorship(context)??{};submitted[fieldName]=siblingData[fieldName]!==void 0;context[SUBMITTED_AUTHORSHIP_CONTEXT_KEY]=submitted;return void 0}
fn created_by_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(" of a package"))
}

// Not ported yet: create of a package
//
// ()=>false
fn updated_by_create_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("create of a package"))
}

// Not ported yet: update of a package
//
// ()=>false
fn updated_by_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("update of a package"))
}

// Not ported yet: setUpdatedBy of a package
//
// ({context,data,overrideAccess,previousValue,req})=>{if(overrideAccess&&wasAuthorshipSubmitted("updatedBy",context)){return data?.updatedBy}return userToRelation(req)??previousValue}
fn updated_by_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("setUpdatedBy of a package"))
}

// Not ported yet: clearUpdatedByOnDuplicate of a package
//
// ({siblingData})=>{delete siblingData.updatedBy}
fn updated_by_before_duplicate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "clearUpdatedByOnDuplicate of a package",
    ))
}

// Not ported yet:  of a package
//
// ({context,siblingData})=>{const submitted=getSubmittedAuthorship(context)??{};submitted[fieldName]=siblingData[fieldName]!==void 0;context[SUBMITTED_AUTHORSHIP_CONTEXT_KEY]=submitted;return void 0}
fn updated_by_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(" of a package"))
}

fn custom_authorship() -> Collection {
    Collection::new("custom-authorship")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .field(
            relationship("createdBy", [])
                .label("Author")
                .max_depth(1)
                .admin(
                    FieldAdmin::new()
                        .disabled(DisabledIn {
                            bulk_edit: Some(true),
                            ..DisabledIn::default()
                        })
                        .hidden(false),
                )
                .create_access(created_by_create_access)
                .update_access(created_by_update_access)
                .before_change(created_by_before_change)
                .before_duplicate(created_by_before_duplicate)
                .before_validate(created_by_before_validate),
        )
        .field(
            relationship("updatedBy", [])
                .label("Editor")
                .max_depth(1)
                .admin(
                    FieldAdmin::new()
                        .disabled(DisabledIn {
                            bulk_edit: Some(true),
                            ..DisabledIn::default()
                        })
                        .hidden(false),
                )
                .create_access(updated_by_create_access)
                .update_access(updated_by_update_access)
                .before_change(updated_by_before_change)
                .before_duplicate(updated_by_before_duplicate)
                .before_validate(updated_by_before_validate),
        )
}

fn raw_authorship() -> Collection {
    Collection::new("raw-authorship")
        .field(text("title"))
        .field(relationship("createdBy", []))
}

fn menu() -> Global {
    Global::new("menu")
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
}

fn group_menu() -> Global {
    Global::new("group-menu")
        .read_access(|_| true)
        .update_access(|_| true)
        .field(group("settings").field(text("label").default_value("Default label")))
        .field(text("title"))
        .versions(GlobalVersions::new().drafts(true))
}

pub fn config(config: Config) -> Config {
    config
        .collection(users())
        .collection(admins())
        .collection(posts())
        .collection(draft_posts())
        .collection(no_authorship())
        .collection(created_only())
        .collection(updated_only())
        .collection(custom_authorship())
        .collection(raw_authorship())
        .global(menu())
        .global(group_menu())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .admin(AdminConfig::new().auto_login(false))
}
