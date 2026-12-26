use cargohold_contracts::{
    FindGlobal, FindGlobalVersionById, FindGlobalVersions, GlobalPermission, Req,
    RestoreGlobalVersion, Result, SanitizedGlobal, Select, UpdateGlobal, ValidateGlobal, Value,
};

use super::{Args, GlobalOperation as Operation, page, to_value};

pub async fn run(
    req: &Req,
    global: &SanitizedGlobal,
    operation: Operation,
    args: Args<'_>,
    select: impl Fn() -> Option<Select>,
) -> Result<Value> {
    let slug = global.slug.as_str();
    let globals = &req.cms.operations.globals;
    let draft = args.is_on("draft");
    let req = req.clone();
    Ok(match operation {
        Operation::DocAccess => {
            let auth = &req.cms.operations.auth;
            let args = GlobalPermission::new(slug);
            to_value(&auth.global_permissions(req.clone(), args).await?)?
        }
        Operation::Find => {
            let mut find = FindGlobal::new(slug).depth(0).draft(draft);
            find.select = select();
            let document = globals.find_global(req.clone(), find).await?;
            document.map_or(Value::Null, Value::Object)
        }
        Operation::FindVersionById => {
            let mut find = FindGlobalVersionById::new(slug, args.id()).depth(0);
            find.select = select();
            let version = globals.find_global_version_by_id(req.clone(), find).await?;
            version.map_or(Value::Null, Value::Object)
        }
        Operation::FindVersions => {
            let (is_paginated, limit) = args.paging(&req);
            let mut find = FindGlobalVersions::new(slug)
                .depth(0)
                .pagination(is_paginated)
                .filter(args.filter());
            find.limit = limit;
            find.page = args.number("page");
            find.select = select();
            find.sort = args.sort();
            page(globals.find_global_versions(req.clone(), find).await?)?
        }
        Operation::RestoreVersion => {
            let args = RestoreGlobalVersion::new(slug, args.id())
                .depth(0)
                .draft(draft);
            globals
                .restore_global_version(req.clone(), args)
                .await?
                .into()
        }
        Operation::Update => {
            let args = UpdateGlobal::new(slug, args.data().unwrap_or_default())
                .depth(0)
                .draft(draft);
            globals.update_global(req.clone(), args).await?.into()
        }
        Operation::Validate => {
            let mut validate = ValidateGlobal::new(slug).draft(draft);
            validate.data = args.data();
            validate.locales = args.locales(&req);
            to_value(&globals.validate_global(req.clone(), validate).await?)?
        }
    })
}
