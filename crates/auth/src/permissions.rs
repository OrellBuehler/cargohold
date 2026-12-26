use std::{
    collections::{BTreeSet, HashMap},
    pin::Pin,
    ptr,
    sync::Arc,
};

use cargohold_contracts::{
    Access, AccessArgs, AdminAccessArgs, AllOr, Block, BlockPermissions, BlockRef,
    BlocksPermissions, CollectionPermissions, Document, DocumentPermission, EntityConfig,
    FallbackLocale, Field, FieldAccessArgs, FieldKind, FieldPermissions, FieldsPermissions,
    FindById, FindGlobal, Function, GlobalPermission, GlobalPermissions, Id, Operation,
    Permissions, Permitted, Req, Result, SanitizedCollection, SanitizedGlobal, Where, db,
    execute_access, field,
};
use indexmap::IndexMap;

use crate::{
    base_access::{is_admin_user, read_collection_versions, read_global_versions},
    user::{Collection, by_id, context},
};

type Grants = [Option<bool>; 4];
type Walked<'a> = Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

fn is_granted(grants: Grants) -> bool {
    grants.into_iter().flatten().all(|is_granted| is_granted)
}

struct Level {
    fields: FieldsPermissions,
    is_all: bool,
}

impl Level {
    fn new() -> Self {
        Self {
            fields: IndexMap::new(),
            is_all: true,
        }
    }

    fn close(self) -> Option<AllOr<FieldsPermissions>> {
        close(self.fields, self.is_all)
    }
}

fn close<T>(found: IndexMap<String, T>, is_all: bool) -> Option<AllOr<IndexMap<String, T>>> {
    if is_all {
        return Some(AllOr::All);
    }
    (!found.is_empty()).then_some(AllOr::Some(found))
}

type BlockKey = (usize, Grants, Vec<usize>);

struct FieldWalk<'a> {
    req: &'a Req,
    requests: [Req; 4],
    entity: EntityConfig,
    id: Option<Id>,
    data: Option<Arc<Document>>,
    active: BTreeSet<usize>,
    reachable: HashMap<usize, BTreeSet<usize>>,
    known: HashMap<BlockKey, BlockPermissions>,
}

fn address(block: &Block) -> usize {
    ptr::from_ref(block).addr()
}

impl<'a> FieldWalk<'a> {
    async fn run(
        req: &'a Req,
        entity: EntityConfig,
        id: Option<Id>,
        data: Option<Arc<Document>>,
        fields: &'a [Field],
        grants: Grants,
    ) -> Result<Option<AllOr<FieldsPermissions>>> {
        let mut walk = Self {
            req,
            requests: [
                Operation::Create,
                Operation::Read,
                Operation::Update,
                Operation::Validate,
            ]
            .map(|operation| request_for(req, operation)),
            entity,
            id,
            data,
            active: BTreeSet::new(),
            reachable: HashMap::new(),
            known: HashMap::new(),
        };
        let mut level = Level::new();
        walk.fields(fields, grants, &mut level).await?;
        Ok(level.close())
    }

    async fn grants(&self, field: &Field, parent: Grants) -> Result<Grants> {
        if matches!(field.kind, FieldKind::Tab(_)) {
            return Ok(parent);
        }
        let access = &field.access;
        let rules = [
            &access.create,
            &access.read,
            &access.update,
            &access.validate,
        ];
        let mut grants = parent;
        for ((grant, rule), req) in grants.iter_mut().zip(rules).zip(&self.requests) {
            if let (Some(grant), Some(rule)) = (grant, rule) {
                *grant = self.call(rule, req).await?;
            }
        }
        Ok(grants)
    }

    async fn call(&self, rule: &Function<FieldAccessArgs, bool>, req: &Req) -> Result<bool> {
        let args = FieldAccessArgs {
            req: req.clone(),
            entity: self.entity.clone(),
            id: self.id.clone(),
            data: self.data.clone(),
            doc: self.data.clone(),
            sibling_data: None,
            block_data: None,
        };
        rule.call(args).await
    }

    fn fields<'b>(
        &'b mut self,
        fields: &'a [Field],
        parent: Grants,
        level: &'b mut Level,
    ) -> Walked<'b> {
        Box::pin(async move {
            for field in fields {
                let Some(name) = field.name() else {
                    self.fields(field.fields(), parent, level).await?;
                    continue;
                };
                let grants = self.grants(field, parent).await?;
                let [create, read, update, validate] = grants.map(|grant| grant == Some(true));
                let mut permissions = FieldPermissions {
                    create,
                    read,
                    update,
                    validate,
                    ..FieldPermissions::default()
                };
                let mut is_all = is_granted(grants);
                match &field.kind {
                    FieldKind::Array(_) | FieldKind::Group(_) | FieldKind::Tab(_) => {
                        let mut nested = Level::new();
                        self.fields(field.fields(), grants, &mut nested).await?;
                        is_all &= nested.is_all;
                        permissions.fields = nested.close();
                    }
                    FieldKind::Blocks(kind) if !kind.blocks.is_empty() => {
                        permissions.blocks = self.blocks(&kind.blocks, grants).await?;
                        is_all &= permissions.blocks == Some(AllOr::All);
                    }
                    _ => {}
                }
                level.is_all &= is_all;
                if is_all {
                    level.fields.insert(name.into(), AllOr::All);
                } else if permissions != FieldPermissions::default() {
                    level.fields.insert(name.into(), AllOr::Some(permissions));
                }
            }
            Ok(())
        })
    }

    async fn blocks(
        &mut self,
        blocks: &'a [BlockRef],
        grants: Grants,
    ) -> Result<Option<AllOr<BlocksPermissions>>> {
        let mut found = IndexMap::new();
        for block in blocks {
            let Some(block) = self.resolve(block) else {
                continue;
            };
            if !found.contains_key(&block.slug) {
                let permissions = self.block(block, grants).await?;
                found.insert(block.slug.clone(), permissions);
            }
        }
        let is_all = is_granted(grants)
            && found
                .values()
                .all(|permissions| permissions.fields == Some(AllOr::All));
        found.retain(|_, permissions| *permissions != BlockPermissions::default());
        let found = found
            .into_iter()
            .map(|(slug, permissions)| (slug, AllOr::Some(permissions)));
        Ok(close(found.collect(), is_all))
    }

    fn resolve(&self, block: &'a BlockRef) -> Option<&'a Block> {
        match block {
            BlockRef::Block(block) => Some(block),
            BlockRef::Slug(slug) => self.req.cms.config.block(slug).map(|block| &block.block),
        }
    }

    async fn block(&mut self, block: &'a Block, grants: Grants) -> Result<BlockPermissions> {
        let address = address(block);
        if self.active.contains(&address) {
            return Ok(BlockPermissions {
                fields: Some(AllOr::Some(IndexMap::new())),
                ..BlockPermissions::default()
            });
        }
        let key = (address, grants, self.active_inside(block));
        if let Some(known) = self.known.get(&key) {
            return Ok(known.clone());
        }
        self.active.insert(address);
        let mut nested = Level::new();
        self.fields(&block.fields, grants, &mut nested).await?;
        self.active.remove(&address);
        let [create, read, update, validate] = grants.map(|grant| grant == Some(true));
        let permissions = BlockPermissions {
            create,
            read,
            update,
            validate,
            fields: nested.close(),
        };
        self.known.insert(key, permissions.clone());
        Ok(permissions)
    }

    fn active_inside(&mut self, block: &'a Block) -> Vec<usize> {
        if self.active.is_empty() {
            return Vec::new();
        }
        let start = address(block);
        if !self.reachable.contains_key(&start) {
            let mut seen = BTreeSet::new();
            let mut waiting = vec![block];
            while let Some(block) = waiting.pop() {
                let mut children = Vec::new();
                self.collect_blocks(&block.fields, &mut children);
                children.retain(|child| seen.insert(address(child)));
                waiting.append(&mut children);
            }
            self.reachable.insert(start, seen);
        }
        let reachable = &self.reachable[&start];
        self.active.intersection(reachable).copied().collect()
    }

    fn collect_blocks(&self, fields: &'a [Field], found: &mut Vec<&'a Block>) {
        for field in fields {
            if let FieldKind::Blocks(kind) = &field.kind {
                found.extend(kind.blocks.iter().filter_map(|block| self.resolve(block)));
            }
            self.collect_blocks(field.fields(), found);
        }
    }
}

enum Target<'a> {
    Any,
    Document(&'a SanitizedCollection, Id),
    Global(&'a SanitizedGlobal),
}

struct RuleCheck<'a> {
    req: &'a Req,
    target: Target<'a>,
    known: Vec<(Where, bool, bool)>,
}

impl RuleCheck<'_> {
    async fn check(&mut self, access: Access, on_versions: bool) -> Result<Permitted> {
        let filter = match access {
            Access::Allow => return Ok(Permitted::Yes),
            Access::Deny => return Ok(Permitted::No),
            Access::Where(filter) => filter,
        };
        let known = self
            .known
            .iter()
            .find(|(known, versions, _)| *versions == on_versions && *known == filter);
        let exists = match known {
            Some((_, _, exists)) => *exists,
            None => {
                let exists = self.exists(filter.clone(), on_versions).await?;
                self.known.push((filter.clone(), on_versions, exists));
                exists
            }
        };
        Ok(if exists {
            Permitted::Where(filter)
        } else {
            Permitted::No
        })
    }

    async fn exists(&self, filter: Where, on_versions: bool) -> Result<bool> {
        let db = &self.req.cms.db;
        let context = context(self.req);
        let locale = self
            .req
            .locale
            .as_ref()
            .map(|locale| locale.as_str().into());
        Ok(match &self.target {
            Target::Any => true,
            Target::Document(collection, id) => {
                let own = match on_versions {
                    true => field("parent").equals(id.clone()),
                    false => by_id(id),
                };
                let count = db::Count {
                    locale,
                    ..db::Count::new(collection.slug.as_str()).filter(filter.and(own))
                };
                let count = match on_versions {
                    true => db.count_versions(&context, count).await?,
                    false => db.count(&context, count).await?,
                };
                count.total_docs > 0
            }
            Target::Global(global) if on_versions => {
                let count = db::CountGlobalVersions {
                    locale,
                    ..db::CountGlobalVersions::new(global.slug.as_str()).filter(filter)
                };
                db.count_global_versions(&context, count).await?.total_docs > 0
            }
            Target::Global(global) => {
                let find = db::FindGlobal {
                    locale,
                    ..db::FindGlobal::new(global.slug.as_str()).filter(filter)
                };
                let found = db.find_global(&context, find).await?;
                found.is_some_and(|global| !global.is_empty())
            }
        })
    }
}

fn granted(permitted: &Permitted) -> Option<bool> {
    Some(*permitted != Permitted::No)
}

fn request_for(req: &Req, operation: Operation) -> Req {
    req.with(|parts| parts.operation = Some(operation))
}

fn plain(req: &Req) -> Req {
    req.with(|parts| parts.fallback_locale = Some(FallbackLocale::Disabled))
}

async fn collection_permissions(
    req: &Req,
    collection: &Collection,
    id: Option<Id>,
    data: Option<Document>,
) -> Result<CollectionPermissions> {
    let slug = collection.slug.as_str();
    let data = match (data.filter(|data| !data.is_empty()), &id) {
        (None, Some(id)) => {
            let find = FindById {
                depth: Some(0),
                override_access: true,
                trash: true,
                ..FindById::new(slug, id.clone())
            };
            let read = &req.cms.operations.read;
            read.find_by_id(plain(req), find).await?
        }
        (data, _) => data,
    };
    let data = data.map(Arc::new);
    let args = AccessArgs {
        id: id.clone(),
        data: data.clone(),
        ..AccessArgs::new(req, slug)
    };
    let mut rules = RuleCheck {
        req,
        target: match &id {
            Some(id) => Target::Document(collection, id.clone()),
            None => Target::Any,
        },
        known: Vec::new(),
    };
    let access = &collection.access;
    let mut permissions = CollectionPermissions::default();
    for (permitted, rule, operation) in [
        (&mut permissions.create, &access.create, Operation::Create),
        (&mut permissions.read, &access.read, Operation::Read),
        (&mut permissions.update, &access.update, Operation::Update),
        (&mut permissions.delete, &access.delete, Operation::Delete),
        (
            &mut permissions.validate,
            &access.validate,
            Operation::Validate,
        ),
    ] {
        let args = AccessArgs {
            req: request_for(req, operation),
            ..args.clone()
        };
        let access = execute_access(rule.as_ref(), args, true).await?;
        *permitted = rules.check(access, false).await?;
    }
    if collection
        .auth
        .get()
        .is_some_and(|auth| auth.max_login_attempts != 0)
    {
        let access = execute_access(access.unlock.as_ref(), args.clone(), true).await?;
        permissions.unlock = rules.check(access, false).await?;
    }
    if collection.versions.is_enabled() {
        let access = read_collection_versions(collection, args).await?;
        permissions.read_versions = rules.check(access, true).await?;
    }
    let grants = [
        granted(&permissions.create),
        granted(&permissions.read),
        granted(&permissions.update),
        granted(&permissions.validate),
    ];
    let entity = EntityConfig::Collection(collection.clone());
    permissions.fields = FieldWalk::run(req, entity, id, data, &collection.fields, grants).await?;
    Ok(permissions)
}

async fn all_global_permissions(
    req: &Req,
    global: &Arc<SanitizedGlobal>,
    data: Option<Document>,
    has_data: bool,
) -> Result<GlobalPermissions> {
    let slug = global.slug.as_str();
    let data = match data.filter(|data| !data.is_empty()) {
        None if has_data => {
            let find = FindGlobal {
                depth: Some(0),
                override_access: true,
                ..FindGlobal::new(slug)
            };
            let globals = &req.cms.operations.globals;
            globals.find_global(plain(req), find).await?
        }
        data => data,
    };
    let data = data.map(Arc::new);
    let args = AccessArgs {
        data: data.clone(),
        ..AccessArgs::new(req, slug)
    };
    let mut rules = RuleCheck {
        req,
        target: match has_data {
            true => Target::Global(global),
            false => Target::Any,
        },
        known: Vec::new(),
    };
    let access = &global.access;
    let mut permissions = GlobalPermissions::default();
    for (permitted, rule, operation) in [
        (&mut permissions.read, &access.read, Operation::Read),
        (&mut permissions.update, &access.update, Operation::Update),
        (
            &mut permissions.validate,
            &access.validate,
            Operation::Validate,
        ),
    ] {
        let args = AccessArgs {
            req: request_for(req, operation),
            ..args.clone()
        };
        let access = execute_access(rule.as_ref(), args, true).await?;
        *permitted = rules.check(access, false).await?;
    }
    if global.versions.is_enabled() {
        let access = read_global_versions(global, args).await?;
        permissions.read_versions = rules.check(access, true).await?;
    }
    let grants = [
        None,
        granted(&permissions.read),
        granted(&permissions.update),
        granted(&permissions.validate),
    ];
    let entity = EntityConfig::Global(global.clone());
    permissions.fields = FieldWalk::run(req, entity, None, data, &global.fields, grants).await?;
    Ok(permissions)
}

pub(crate) async fn permissions(req: Req) -> Result<Permissions> {
    let config = &req.cms.config;
    let mut permissions = Permissions::default();
    if let Some(user) = &req.user
        && is_admin_user(&req)
    {
        let slug = user.collection();
        let collection = config.collection(slug);
        let access = collection.and_then(|collection| collection.access.admin.as_ref());
        permissions.can_access_admin = match access {
            Some(access) => {
                let args = AdminAccessArgs {
                    req: req.clone(),
                    slug: slug.into(),
                };
                access.call(args).await?
            }
            None => true,
        };
    }
    for collection in &config.collections {
        let found = collection_permissions(&req, collection, None, None).await?;
        if found != CollectionPermissions::default() {
            permissions
                .collections
                .insert(collection.slug.clone(), found);
        }
    }
    for global in &config.globals {
        let found = all_global_permissions(&req, global, None, false).await?;
        if found != GlobalPermissions::default() {
            permissions.globals.insert(global.slug.clone(), found);
        }
    }
    Ok(permissions)
}

pub(crate) async fn document_permissions(
    req: Req,
    args: DocumentPermission,
) -> Result<CollectionPermissions> {
    let collection = req.cms.collection(&args.collection)?;
    let mut permissions = collection_permissions(&req, collection, args.id, args.data).await?;
    if permissions == CollectionPermissions::default() {
        permissions.fields = Some(AllOr::default());
    }
    Ok(permissions)
}

pub(crate) async fn global_permissions(
    req: Req,
    args: GlobalPermission,
) -> Result<GlobalPermissions> {
    let global = req.cms.global(&args.slug)?;
    let mut permissions = all_global_permissions(&req, global, args.data, true).await?;
    if permissions == GlobalPermissions::default() {
        permissions.fields = Some(AllOr::default());
    }
    Ok(permissions)
}
