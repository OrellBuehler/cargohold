use cargohold::{
    Access, AccessArgs, AdminAccessArgs, BlockRef, Config, Error, Field, FieldAccessArgs,
    FieldKind, Function, Plugin, Req, Value, json,
};

pub fn test_rbac_plugin() -> Plugin {
    Plugin::new(|mut config: Config| {
        for collection in &mut config.collections {
            let slug = collection.slug.clone();
            if slug == "users" {
                collection.fields.push(json("rbac").save_to_jwt().into());
            }
            let access = &mut collection.access;
            let rule = |operation: &str| Rule::new("collections", &slug, operation);
            access.admin = Some(admin_access(access.admin.take(), rule("admin")));
            for (own, operation) in [
                (&mut access.create, "create"),
                (&mut access.delete, "delete"),
                (&mut access.read, "read"),
                (&mut access.read_versions, "readVersions"),
                (&mut access.unlock, "unlock"),
                (&mut access.update, "update"),
            ] {
                *own = Some(entity_access(own.take(), rule(operation)));
            }
            field_access(&mut collection.fields, &slug);
        }
        for global in &mut config.globals {
            let slug = global.slug.clone();
            let access = &mut global.access;
            for (own, operation) in [
                (&mut access.read, "read"),
                (&mut access.read_versions, "readVersions"),
                (&mut access.update, "update"),
            ] {
                *own = Some(entity_access(
                    own.take(),
                    Rule::new("globals", &slug, operation),
                ));
            }
            field_access(&mut global.fields, &slug);
        }
        config
    })
    .slug("test-rbac")
    .order(i64::MAX)
}

#[derive(Clone)]
struct Rule([String; 3]);

impl Rule {
    fn new(kind: &str, name: &str, operation: &str) -> Self {
        Self([kind.into(), name.into(), operation.into()])
    }

    fn allows(&self, req: &Req) -> bool {
        let rbac = req.user.as_ref().and_then(|user| user.get("rbac"));
        let mut rule = rbac.unwrap_or(&Value::Null);
        for name in &self.0 {
            rule = &rule[name.as_str()];
        }
        *rule != Value::Bool(false)
    }
}

fn admin_access(
    existing: Option<Function<AdminAccessArgs, bool>>,
    rule: Rule,
) -> Function<AdminAccessArgs, bool> {
    Function::new(move |args: AdminAccessArgs| {
        let (existing, rule) = (existing.clone(), rule.clone());
        async move {
            let req = args.req.clone();
            let is_allowed = match existing {
                Some(existing) => existing.call(args).await?,
                None => {
                    let user = req.user.as_ref().map(|user| user.collection());
                    user == req.cms.config.admin.user.as_deref()
                }
            };
            Ok::<_, Error>(is_allowed && rule.allows(&req))
        }
    })
}

fn entity_access(
    existing: Option<Function<AccessArgs, Access>>,
    rule: Rule,
) -> Function<AccessArgs, Access> {
    Function::new(move |args: AccessArgs| {
        let (existing, rule) = (existing.clone(), rule.clone());
        async move {
            let req = args.req.clone();
            let access = match existing {
                Some(existing) => existing.call(args).await?,
                None => req.user.is_some().into(),
            };
            Ok::<_, Error>(match rule.allows(&req) {
                true => access,
                false => Access::Deny,
            })
        }
    })
}

fn field_access(fields: &mut [Field], path: &str) {
    for field in fields {
        let path = match &field.name {
            Some(name) => format!("{path}.{name}"),
            None => path.to_owned(),
        };
        if field.name.is_some() {
            let access = &mut field.access;
            for (own, operation) in [
                (&mut access.create, "create"),
                (&mut access.read, "read"),
                (&mut access.update, "update"),
            ] {
                let rule = Rule::new("fields", &path, operation);
                let existing = own.take();
                *own = Some(Function::new(move |args: FieldAccessArgs| {
                    let (existing, rule) = (existing.clone(), rule.clone());
                    async move {
                        let req = args.req.clone();
                        let is_allowed = match existing {
                            Some(existing) => existing.call(args).await?,
                            None => true,
                        };
                        Ok::<_, Error>(is_allowed && rule.allows(&req))
                    }
                }));
            }
        }
        if let FieldKind::Blocks(kind) = &mut field.kind {
            for block in &mut kind.blocks {
                if let BlockRef::Block(block) = block {
                    let path = format!("{path}.{}", block.slug);
                    field_access(&mut block.fields, &path);
                }
            }
        } else if let Some(fields) = field.fields_mut() {
            field_access(fields, &path);
        }
    }
}
