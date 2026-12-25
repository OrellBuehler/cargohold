use super::{names::*, objects::has_drafts, policies::Scope, *};
use crate::resolve::CollectionOperation as Op;
use cargohold_contracts::{Auth, DisabledLocalStrategy, email, text};

impl Builder<'_> {
    pub fn collections(&mut self) -> Result<()> {
        let config = self.config;
        for collection in &config.collections {
            self.collection(collection)?;
        }
        Ok(())
    }

    fn collection(&mut self, collection: &Arc<SanitizedCollection>) -> Result<()> {
        let graphql = match &collection.graphql {
            Toggle::Disabled => return Ok(()),
            Toggle::Unset => Default::default(),
            Toggle::Enabled(graphql) => graphql.clone(),
        };
        let from_slug = from_slug(&collection.slug);
        let own = |name: Option<String>| {
            name.filter(|name| !name.is_empty())
                .map(|name| joined_words(&name))
        };
        let singular = own(graphql.singular_name).unwrap_or(from_slug.singular);
        let mut plural = own(graphql.plural_name).unwrap_or(from_slug.plural);
        if singular == plural {
            plural = format!("all{singular}");
        }
        let resolver = |operation| Resolver::Collection(collection.clone(), operation);
        let boolean = scalar(Scalar::Boolean);
        let int = scalar(Scalar::Int);
        let string = scalar(Scalar::String);
        let fields = &collection.fields;
        let auth = collection.auth.get();
        let id = required(self.collection_id(collection));

        let mut base = Fields::new();
        let mut where_fields = fields.clone();
        if top_level_id(fields).is_none() {
            base.extend(plain([("id", id.clone())]));
            where_fields.push(self.id_field());
        }
        if auth.is_some() {
            base.extend(plain([("_strategy", string.clone())]));
        }
        let object = self.lazy_object(
            &singular,
            Object {
                fields: fields.clone(),
                base,
                collection: Some(collection.slug.clone()),
                force_nullable: has_drafts(collection),
                parent_is_localized: false,
                parent_name: singular.clone(),
            },
        );
        let where_input = self.where_input(&singular, &where_fields);
        self.collections.insert(
            collection.slug.clone(),
            CollectionTypes {
                object,
                where_input,
            },
        );

        let mut update_fields = fields.clone();
        if let Some(auth) = auth {
            let optional = match &auth.disable_local_strategy {
                Toggle::Enabled(DisabledLocalStrategy {
                    optional_password, ..
                }) => (*optional_password).then_some(true),
                Toggle::Unset | Toggle::Disabled => Some(false),
            };
            if let Some(is_optional) = optional {
                let mut password: Field = text("password").into();
                password.required = !is_optional;
                update_fields.push(password);
            }
        }
        let mut create_fields = update_fields.clone();
        let has_own_id = collection
            .flattened_fields
            .iter()
            .any(|field| field.name() == Some("id"));
        if self.allow_id_on_create && !has_own_id {
            create_fields.push(self.id_field());
        }
        update_fields.retain(|field| !(field.affects_data() && field.name() == Some("id")));
        let create_input = self
            .mutation_input(&singular, &create_fields, false, false)
            .map(|id| ("data", required(id)));
        let update_input = self
            .mutation_input(&format!("{singular}Update"), &update_fields, true, false)
            .map(|id| ("data", required(id)));
        let validation_input = self
            .mutation_input(
                &format!("{singular}Validation"),
                &create_fields,
                true,
                false,
            )
            .map(|id| ("data", named(id)));

        if !graphql.disable_queries {
            let mut args = vec![("id", id.clone()), ("draft", boolean.clone())];
            args.extend(self.locale_args());
            args.extend([("select", boolean.clone()), ("trash", boolean.clone())]);
            self.query.insert(
                singular.clone(),
                FieldDef::new(object, resolver(Op::FindById)).args(args),
            );
            let mut args = vec![("draft", boolean.clone()), ("where", named(where_input))];
            args.extend(self.locale_args());
            args.extend(page_args());
            let page = self.paginated_list(&plural, object);
            self.query.insert(
                plural.clone(),
                FieldDef::new(page, resolver(Op::Find)).args(args),
            );
            let count = self.object(
                format!("count{plural}"),
                plain([("totalDocs", int.clone())]),
            );
            let mut args = vec![
                ("draft", boolean.clone()),
                ("trash", boolean.clone()),
                ("where", named(where_input)),
            ];
            args.extend(self.locale_arg());
            self.query.insert(
                format!("count{plural}"),
                FieldDef::new(count, resolver(Op::Count)).args(args),
            );
            let policy = self.collection_policy(collection, Scope::Document);
            self.query.insert(
                format!("docAccess{singular}"),
                FieldDef::new(policy, resolver(Op::DocAccess)).args([("id", id.clone())]),
            );
        }

        if !graphql.disable_mutations {
            let mut args = Vec::new();
            args.extend(create_input.clone());
            args.push(("draft", boolean.clone()));
            args.extend(self.locale_arg());
            self.mutation.insert(
                format!("create{singular}"),
                FieldDef::new(object, resolver(Op::Create)).args(args),
            );
            let mut args = vec![("id", id.clone()), ("autosave", boolean.clone())];
            args.extend(update_input);
            args.push(("draft", boolean.clone()));
            args.extend(self.locale_arg());
            args.push(("trash", boolean.clone()));
            self.mutation.insert(
                format!("update{singular}"),
                FieldDef::new(object, resolver(Op::Update)).args(args),
            );
            let mut args = vec![("id", id.nullable().clone())];
            args.extend(validation_input);
            args.push(("draft", boolean.clone()));
            args.extend(self.locale_arg());
            self.mutation.insert(
                format!("validate{singular}"),
                FieldDef::new(self.validation_result, resolver(Op::Validate)).args(args),
            );
            self.mutation.insert(
                format!("delete{singular}"),
                FieldDef::new(object, resolver(Op::Delete))
                    .args([("id", id.clone()), ("trash", boolean.clone())]),
            );
            if collection.disable_duplicate != Some(true) {
                let mut args = vec![("id", id.clone())];
                args.extend(create_input);
                self.mutation.insert(
                    format!("duplicate{singular}"),
                    FieldDef::new(object, resolver(Op::Duplicate)).args(args),
                );
            }
        }

        if collection.versions.is_enabled() {
            let version_id = scalar(id_scalar(self.id_type));
            let mut fields: Vec<Field> =
                cargohold_query::collection_version_fields(self.config, collection)
                    .into_iter()
                    .map(|field| field.field)
                    .collect();
            fields.extend(self.version_fields());
            let version_name = format!("{singular}Version");
            let version = self.lazy_object(
                &version_name,
                Object {
                    fields: fields.clone(),
                    base: Fields::new(),
                    collection: Some(collection.slug.clone()),
                    force_nullable: has_drafts(collection),
                    parent_is_localized: false,
                    parent_name: version_name.clone(),
                },
            );
            if !graphql.disable_queries {
                let mut args = vec![("id", version_id.clone())];
                args.extend(self.locale_args());
                args.push(("trash", boolean.clone()));
                self.query.insert(
                    format!("version{}", format_name(&singular)),
                    FieldDef::new(version, resolver(Op::FindVersionById)).args(args),
                );
                let page =
                    self.paginated_list(format!("versions{}", format_name(&plural)), version);
                let filter = self.where_input(&format!("versions{singular}"), &fields);
                let mut args = vec![("where", named(filter))];
                args.extend(self.locale_args());
                args.extend(page_args());
                self.query.insert(
                    format!("versions{plural}"),
                    FieldDef::new(page, resolver(Op::FindVersions)).args(args),
                );
            }
            if !graphql.disable_mutations {
                self.mutation.insert(
                    format!("restoreVersion{}", format_name(&singular)),
                    FieldDef::new(object, resolver(Op::RestoreVersion))
                        .args([("id", version_id), ("draft", boolean.clone())]),
                );
            }
        }

        if !graphql.disable_mutations && collection.upload.is_enabled() {
            self.mutation.insert(
                format!("renameFile{}", format_name(&singular)),
                FieldDef::new(object, resolver(Op::RenameFile)).args([
                    ("id", id),
                    ("draft", boolean.clone()),
                    ("filename", string.clone().non_null()),
                ]),
            );
        }

        let Some(auth) = auth else { return Ok(()) };
        if !graphql.disable_queries {
            let me = self.object(
                format_name(&format!("{}Me", collection.slug)),
                plain([
                    ("collection", string.clone()),
                    ("exp", int.clone()),
                    ("token", string.clone()),
                    ("user", named(object)),
                ]),
            );
            self.query
                .insert(format!("me{singular}"), FieldDef::new(me, resolver(Op::Me)));
            self.query.insert(
                format!("initialized{singular}"),
                FieldDef::new(boolean.clone(), resolver(Op::Initialized)),
            );
        }
        if graphql.disable_mutations {
            return Ok(());
        }
        let refresh_token = auth
            .refresh_tokens
            .is_enabled()
            .then(|| ("refreshToken", string.clone()));
        let token_user = self.token_user(collection, auth);
        let mut refreshed = plain([("exp", int.clone()), ("refreshedToken", string.clone())]);
        refreshed.extend(
            refresh_token
                .clone()
                .into_iter()
                .flat_map(|field| plain([field])),
        );
        refreshed.extend(plain([("user", named(token_user))]));
        let refreshed = self.object(
            format_name(&format!("{}Refreshed{singular}", collection.slug)),
            refreshed,
        );
        self.mutation.insert(
            format!("refreshToken{singular}"),
            FieldDef::new(refreshed, resolver(Op::RefreshToken)).args(refresh_token.clone()),
        );
        self.mutation.insert(
            format!("logout{singular}"),
            FieldDef::new(string.clone(), resolver(Op::Logout))
                .args([("allSessions", boolean.clone())]),
        );
        if auth.disable_local_strategy.is_enabled() {
            return Ok(());
        }
        let login = auth.login_with_username.get();
        let mut auth_args = Vec::new();
        if login.is_none_or(|login| login.allow_email_login) {
            auth_args.push(("email", string.clone().non_null()));
        }
        if login.is_some() {
            auth_args.push(("username", string.clone().non_null()));
        }
        if auth.max_login_attempts > 0 {
            self.mutation.insert(
                format!("unlock{singular}"),
                FieldDef::new(boolean.clone().non_null(), resolver(Op::Unlock))
                    .args(auth_args.clone()),
            );
        }
        let mut result = plain([("exp", int)]);
        result.extend(refresh_token.into_iter().flat_map(|field| plain([field])));
        result.extend(plain([("token", string.clone()), ("user", named(object))]));
        let result = self.object(
            format_name(&format!("{}LoginResult", collection.slug)),
            result,
        );
        let password = ("password", string.clone());
        let mut args = auth_args.clone();
        args.push(password.clone());
        self.mutation.insert(
            format!("login{singular}"),
            FieldDef::new(result, resolver(Op::Login)).args(args),
        );
        self.mutation.insert(
            format!("forgotPassword{singular}"),
            FieldDef::new(boolean.clone().non_null(), resolver(Op::ForgotPassword)).args(auth_args),
        );
        let reset = self.object(
            format_name(&format!("{}ResetPassword", collection.slug)),
            plain([("token", string.clone()), ("user", named(object))]),
        );
        self.mutation.insert(
            format!("resetPassword{singular}"),
            FieldDef::new(reset, resolver(Op::ResetPassword))
                .args([password, ("token", string.clone())]),
        );
        self.mutation.insert(
            format!("verifyEmail{singular}"),
            FieldDef::new(boolean, resolver(Op::VerifyEmail)).args([("token", string)]),
        );
        Ok(())
    }

    fn token_user(&mut self, collection: &SanitizedCollection, auth: &Auth) -> TypeId {
        use cargohold_contracts::SaveToJwt;
        let is_saved = |field: &&Field| {
            field.affects_data()
                && match &field.save_to_jwt {
                    Some(SaveToJwt::Enabled(is_saved)) => *is_saved,
                    Some(SaveToJwt::As(name)) => !name.is_empty(),
                    None => false,
                }
        };
        let mut fields: Vec<Field> = collection.fields.iter().filter(is_saved).cloned().collect();
        let is_without_email = auth.disable_local_strategy.is_enabled()
            || auth
                .login_with_username
                .get()
                .is_some_and(|login| !login.allow_email_login && !login.require_email);
        if !is_without_email {
            fields.push(email("email").required().into());
        }
        fields.push(text("collection").required().into());
        fields.push(text("_strategy").into());
        let name = format_name(&format!("{}JWT", collection.slug));
        self.lazy_object(
            &name,
            Object {
                fields,
                parent_name: name.clone(),
                ..Object::default()
            },
        )
    }
}

fn page_args() -> [(&'static str, TypeRef); 6] {
    [
        ("limit", scalar(Scalar::Int)),
        ("page", scalar(Scalar::Int)),
        ("pagination", scalar(Scalar::Boolean)),
        ("select", scalar(Scalar::Boolean)),
        ("sort", scalar(Scalar::String)),
        ("trash", scalar(Scalar::Boolean)),
    ]
}
