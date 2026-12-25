use cargohold_contracts::{
    Document, DocumentExt, EntityConfig, Error, GetUpcomingScheduledPublish, Id, QueueJob, Req,
    Result, SchedulePublishCall, Value, Where,
    db::{DbContext, Find},
    field, json,
};
use tracing::error;

use crate::{
    document::{
        permissions::permissions,
        state::{drafts, upcoming_schedule},
    },
    entity,
};

const JOBS: &str = "payload-jobs";
const TASK: &str = "schedulePublish";

struct Target<'a> {
    collection: Option<&'a str>,
    global: Option<&'a str>,
    id: Option<Id>,
}

impl<'a> Target<'a> {
    fn new(doc: Option<&'a Document>, global: Option<&'a str>) -> Self {
        Self {
            collection: doc.and_then(|doc| doc.text("relationTo")),
            global,
            id: doc.and_then(|doc| Id::from_value(doc.get("value")?)),
        }
    }

    async fn check(&self, req: &Req) -> Result<EntityConfig> {
        let forbidden = || Error::forbidden(&req.i18n);
        let config = &req.cms.config;
        let entity = match (self.collection, self.global, &self.id) {
            (Some(slug), None, Some(_)) => config
                .collection(slug)
                .map(|collection| EntityConfig::Collection(collection.clone())),
            (None, Some(slug), _) => config
                .global(slug)
                .map(|global| EntityConfig::Global(global.clone())),
            _ => None,
        };
        let entity = entity
            .filter(|entity| {
                drafts(entity).is_some_and(|drafts| drafts.schedule_publish.is_enabled())
            })
            .ok_or_else(forbidden)?;
        let id = self.id.as_ref();
        let id = id.filter(|_| entity::collection(&entity).is_some());
        let allowed = permissions(req, &entity, id, None).await;
        if allowed.can_publish {
            Ok(entity)
        } else {
            Err(forbidden())
        }
    }
}

async fn jobs(req: &Req, find: Find) -> Result<Vec<Document>> {
    let context = DbContext {
        transaction: None,
        i18n: req.i18n.clone(),
    };
    Ok(req.cms.db.find(&context, find.limit(0)).await?.docs)
}

pub(crate) async fn upcoming(req: &Req, args: GetUpcomingScheduledPublish) -> Result<Value> {
    let target = Target {
        collection: args.collection_slug.as_deref(),
        global: args.global_slug.as_deref(),
        id: args.id,
    };
    let entity = target.check(req).await?;
    let find = Find::new(JOBS)
        .sort("waitUntil")
        .filter(upcoming_schedule(&entity, target.id.as_ref()));
    let events = jobs(req, find).await?.into_iter().map(|job| {
        let input = |name: &str| job.at(&format!("input.{name}")).cloned();
        let is_unpublish = input("type").is_some_and(|kind| kind == "unpublish");
        let mut shown = Document::new();
        shown.insert(
            "type".into(),
            if is_unpublish { "unpublish" } else { "publish" }.into(),
        );
        for name in ["locale", "timezone"] {
            if let Some(value) = input(name) {
                shown.insert(name.into(), value);
            }
        }
        json!({ "id": job.get("id"), "input": shown, "waitUntil": job.get("waitUntil") })
    });
    Ok(events.collect())
}

fn locale(locale: Option<&str>) -> Option<&str> {
    locale.filter(|locale| *locale != "all")
}

async fn is_scheduled(req: &Req, call: &SchedulePublishCall, date: &str) -> Result<bool> {
    let doc = call.doc.as_ref();
    let mut filters = vec![
        field("taskSlug").equals(TASK),
        field("waitUntil").equals(date),
        field("completedAt").exists(false),
        field("hasError").not_equals(true),
    ];
    filters.push(match doc {
        Some(doc) => {
            field("input.doc.relationTo").equals(doc.get("relationTo").cloned().unwrap_or_default())
        }
        None => field("input.global").equals(call.global.as_deref().unwrap_or_default()),
    });
    let pending = jobs(req, Find::new(JOBS).filter(Where::all_of(filters))).await?;
    let id = |doc: Option<&Value>| doc.and_then(|doc| Id::from_value(doc.get("value")?));
    let id_of = |id: Option<Id>| id.map(|id| id.to_string());
    let wanted = id_of(doc.and_then(|doc| Id::from_value(doc.get("value")?)));
    Ok(pending.iter().any(|job| {
        let input = |name: &str| job.at(&format!("input.{name}"));
        let text = |name: &str| input(name).and_then(Value::as_str);
        let has_same_target = doc.is_none() || id_of(id(input("doc"))) == wanted;
        has_same_target
            && text("type").unwrap_or("publish") == call.kind.as_deref().unwrap_or("publish")
            && locale(text("locale")) == locale(call.locale_to_publish.as_deref())
    }))
}

async fn remove(req: &Req, id: &Id) -> Result<()> {
    let delete = cargohold_contracts::DeleteById::new(JOBS, id.clone()).override_access(true);
    let write = &req.cms.operations.write;
    write.delete_by_id(req.clone(), delete).await.map(drop)
}

async fn add(req: &Req, call: SchedulePublishCall) -> Result<Option<String>> {
    if let Some(date) = &call.date
        && is_scheduled(req, &call, date).await?
    {
        return Ok(Some(req.t("version:duplicateScheduledEvent")));
    }
    let kind = call.kind.filter(|kind| !kind.is_empty());
    let mut input = Document::from_iter([(
        "type".into(),
        kind.unwrap_or_else(|| "publish".into()).into(),
    )]);
    let locale = call.locale_to_publish.filter(|locale| locale != "all");
    let user = req
        .user
        .as_ref()
        .map(|user| json!({ "relationTo": user.collection(), "value": user.get("id") }));
    let entries = [
        ("doc", call.doc.map(Value::Object)),
        ("global", call.global.map(Value::String)),
        ("locale", locale.map(Value::String)),
        ("timezone", call.timezone.map(Value::String)),
        ("user", user),
    ];
    for (name, value) in entries {
        if let Some(value) = value {
            input.insert(name.into(), value);
        }
    }
    let mut job = QueueJob::new()
        .task(TASK)
        .input(input)
        .override_access(true);
    job.wait_until = call.date;
    req.cms.operations.jobs.queue(req.clone(), job).await?;
    Ok(None)
}

pub(crate) async fn change(req: &Req, call: SchedulePublishCall) -> Result<Value> {
    let delete_id = call.delete_id.clone();
    if let Some(id) = &delete_id {
        let find = Find::new(JOBS).filter(field("id").equals(id.clone()));
        let job = jobs(req, find).await?.into_iter().next();
        let job = job.filter(|job| job.text("taskSlug") == Some(TASK));
        let job = job.ok_or_else(|| Error::forbidden(&req.i18n))?;
        let doc = job.at("input.doc").and_then(Value::as_object);
        let global = job.at("input.global").and_then(Value::as_str);
        Target::new(doc, global).check(req).await?;
    } else {
        Target::new(call.doc.as_ref(), call.global.as_deref())
            .check(req)
            .await?;
    }
    let result = match &delete_id {
        Some(id) => remove(req, id).await.map(|()| None),
        None => add(req, call).await,
    };
    Ok(match result {
        Ok(None) => json!({ "message": req.t("general:success") }),
        Ok(Some(problem)) => json!({ "error": problem }),
        Err(problem) => {
            error!("the publishing schedule could not be changed: {problem}");
            json!({ "error": req.t("error:unspecific") })
        }
    })
}
