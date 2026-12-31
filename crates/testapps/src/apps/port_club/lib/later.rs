use cargohold::{
    Cms, Document, LocalApi, QueueJob, Req, Result, RunJobs, Value, field,
    js::{
        Assign, ErrorPart, Held, Js, Prop, Set, Shared, big_add, big_int, big_multiply,
        in_background, log, now_ms, open_transaction, sleep, sql,
    },
};

use crate::apps::port_club::lib::db;

pub async fn note_later(cms: &Cms, name: Option<&Value>) -> Result<()> {
    let queued = match cms
        .queue(
            QueueJob::new()
                .input(Document::new().with("name", name))
                .override_access(true)
                .task("noteGood"),
        )
        .await
    {
        Ok(queued) => queued,
        Err(error) => {
            if error.is("ValidationError") {
                return Ok(());
            }
            return Err(error);
        }
    };
    {
        let cms = cms.clone();
        let name = name.cloned();
        let queued = queued.clone();
        in_background(async move {
            let name = name.as_ref();
            if let Err(error) = cms
                .run(
                    RunJobs::new()
                        .limit(1)
                        .override_access(true)
                        .filter(field("id").equals(queued.prop("id").cloned())),
                )
                .await
            {
                log::warn(format!(
                    "{} The next run tries it again",
                    log::text(
                        Document::new()
                            .with("error", error.error_text())
                            .with("id", queued.prop("id"))
                            .with("name", name)
                    )
                ));
            }
            Ok(())
        });
    }
    Ok(())
}

pub async fn note_later_2(cms: &Cms, name: Option<&Value>, req: &Req) -> Result<()> {
    let queued = match cms
        .queue(
            QueueJob::new()
                .input(Document::new().with("name", name))
                .override_access(true)
                .req(req)
                .task("noteGood"),
        )
        .await
    {
        Ok(queued) => queued,
        Err(error) => {
            if error.is("ValidationError") && req.transaction.is_none() {
                return Ok(());
            }
            return Err(error);
        }
    };
    {
        let cms = cms.clone();
        let name = name.cloned();
        let queued = queued.clone();
        in_background(async move {
            let name = name.as_ref();
            if let Err(error) = cms
                .run(
                    RunJobs::new()
                        .limit(1)
                        .override_access(true)
                        .filter(field("id").equals(queued.prop("id").cloned())),
                )
                .await
            {
                log::warn(format!(
                    "{} The next run tries it again",
                    log::text(
                        Document::new()
                            .with("error", error.error_text())
                            .with("id", queued.prop("id"))
                            .with("name", name)
                    )
                ));
            }
            Ok(())
        });
    }
    Ok(())
}

pub fn after_commit(req: &Req, work: impl Future<Output = Result<()>> + Send + 'static) {
    let started = now_ms();
    {
        let req = req.clone();
        in_background(async move {
            sleep(20).await;
            loop {
                if open_transaction(&req).is_some() && (now_ms() - started) < 20000.0 {
                    sleep(20).await;
                    continue;
                }
                work.await?;
                break;
            }
            Ok(())
        });
    }
}

pub fn lock_running() -> Held<Set> {
    static RUNNING: Shared<Set> = Shared::new(Set::default);
    RUNNING.lock()
}

pub async fn count_of_2(cms: &Cms, key: Option<&Value>) -> Result<Option<Value>> {
    loop {
        let running = lock_running();
        if !running.contains(key) {
            break;
        }
        drop(running);
        sleep(5).await;
    }
    Ok(cms.kv.get(&key.to_text()).await?.defined_or(Value::Null))
}

pub fn places_of(shelf: Option<&Value>, ids: Option<&Value>) -> Result<Option<Value>> {
    Set::new({
        let mut items = Vec::new();
        for id in ids.list().into_iter().flatten() {
            items.push(Value::from(
                big_add(big_multiply(big_int(shelf)?, 1000000000)?, big_int(id)?)?.to_string(),
            ));
        }
        Value::Array(items)
    })
    .values()
    .try_sorted(|a, b| {
        if big_int(a)? < big_int(b)? {
            Ok(-1.0)
        } else {
            if big_int(a)? > big_int(b)? {
                Ok(1.0)
            } else {
                Ok(0.0)
            }
        }
    })
}

pub async fn hold_all(req: &Req, shelf: Option<&Value>, ids: Option<&Value>) -> Result<()> {
    let db = db::database_of(req);
    for place in places_of(shelf, ids)?.each().iter() {
        db.execute(sql(
            "SELECT pg_advisory_xact_lock($1::bigint)",
            [place.to_json()],
        ))
        .await?;
    }
    Ok(())
}
