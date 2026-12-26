use std::sync::Arc;

use cargohold_contracts::{Document, DocumentExt, Id, Result, SanitizedCollection, Value, json};
use jiff::Timestamp;

use crate::{
    Ask, Documents, Run, Totals,
    difference::{Phase, compare},
    reads::is_internal,
};

const GENERATED: [&str; 6] = [
    "createdAt",
    "createdBy",
    "globalType",
    "id",
    "updatedAt",
    "updatedBy",
];
const PER_COLLECTION: usize = 2;

struct Writer<'a> {
    run: &'a Arc<Run>,
    role: &'a str,
    phase: Phase,
    totals: &'a mut Totals,
}

impl Writer<'_> {
    async fn send(&mut self, asks: [Ask; 2]) -> Result<[Option<Id>; 2]> {
        let outcome = self.run.ask_both(self.role, [&asks[0], &asks[1]]).await?;
        let mut differences = compare(self.phase, &outcome.original, &outcome.ported);
        differences.retain(|difference| {
            let is_id = difference.place == "id" || difference.place.ends_with(".id");
            !is_id && (difference.place != "the address" || asks[0].path == asks[1].path)
        });
        self.totals
            .add(self.run, self.role, &asks[0], differences, &outcome);
        Ok([&outcome.original, &outcome.ported].map(|answer| {
            let body = answer.body.as_ref()?;
            body.get("doc")?.as_object()?.id()
        }))
    }

    async fn both(&mut self, ask: Ask) -> Result<[Option<Id>; 2]> {
        self.send([ask.clone(), ask]).await
    }

    async fn on_copy(&mut self, ids: &[Id; 2], ask: impl Fn(&Id) -> Ask) -> Result<()> {
        self.send([ask(&ids[0]), ask(&ids[1])]).await?;
        Ok(())
    }

    async fn change_copy(
        &mut self,
        base: &str,
        collection: &SanitizedCollection,
        doc: &Document,
        ids: &[Id; 2],
    ) -> Result<()> {
        let mut data = doc.clone();
        for key in GENERATED {
            data.shift_remove(key);
        }
        let at = |id: &Id, query: &str| Ask::new("PATCH", format!("{base}/{id}?{query}"));
        self.on_copy(ids, |id| at(id, "depth=0").body(data.clone().into()))
            .await?;
        let has_drafts = collection
            .versions
            .get()
            .is_some_and(|versions| versions.drafts.get().is_some());
        if has_drafts {
            for (query, status) in [
                ("depth=0&draft=true", "draft"),
                ("depth=0", "draft"),
                ("depth=0", "published"),
            ] {
                self.on_copy(ids, |id| at(id, query).body(json!({ "_status": status })))
                    .await?;
            }
        }
        if collection.versions.get().is_some() {
            self.on_copy(ids, |id| {
                let filter = format!("where[parent][equals]={id}&depth=0&sort=createdAt");
                Ask::get(format!("{base}/versions?{filter}"))
            })
            .await?;
        }
        self.on_copy(ids, |id| Ask::get(format!("{base}/{id}?depth=1")))
            .await
    }

    async fn collection(
        &mut self,
        base: &str,
        collection: &SanitizedCollection,
        docs: &[Document],
    ) -> Result<()> {
        for doc in docs.iter().take(PER_COLLECTION) {
            let Some(id) = doc.id() else { continue };
            let copy = Ask::new("POST", format!("{base}/{id}/duplicate?depth=0"));
            if let [Some(one), Some(other)] = self.both(copy.body(json!({}))).await? {
                let ids = [one, other];
                self.change_copy(base, collection, doc, &ids).await?;
                self.on_copy(&ids, |id| {
                    Ask::new("DELETE", format!("{base}/{id}?depth=0"))
                })
                .await?;
                self.on_copy(&ids, |id| Ask::get(format!("{base}/{id}")))
                    .await?;
            } else if self.role == crate::VISITOR {
                let ask = Ask::new("PATCH", format!("{base}/{id}?depth=0"));
                self.both(ask.body(json!({}))).await?;
                self.both(Ask::new("DELETE", format!("{base}/{id}?depth=0")))
                    .await?;
            }
        }
        let keys = docs.first().into_iter().flat_map(Document::keys);
        let wrong = keys.map(|key| (key.clone(), json!({ "wrong": [1, null] })));
        let wrong: Document = wrong
            .filter(|(key, _)| !GENERATED.contains(&key.as_str()))
            .collect();
        for data in [Document::new(), wrong] {
            let ask = Ask::new("POST", format!("{base}?depth=0")).body(data.into());
            if let [Some(one), Some(other)] = self.both(ask).await? {
                self.on_copy(&[one, other], |id| {
                    Ask::new("DELETE", format!("{base}/{id}?depth=0"))
                })
                .await?;
            }
        }
        Ok(())
    }
}

pub async fn write(
    run: &Arc<Run>,
    role: &str,
    documents: &Documents,
    totals: &mut Totals,
) -> Result<()> {
    let config = run.config.clone();
    let api = &config.routes.api;
    let mut writer = Writer {
        run,
        role,
        phase: Phase::Write {
            since: Timestamp::now(),
        },
        totals,
    };
    let collections = config.collections.iter();
    for collection in collections.filter(|collection| !is_internal(&collection.slug)) {
        let docs = documents
            .get(&collection.slug)
            .map_or(&[][..], Vec::as_slice);
        let base = format!("{api}/{}", collection.slug);
        writer.collection(&base, collection, docs).await?;
    }
    for global in config
        .globals
        .iter()
        .filter(|global| !is_internal(&global.slug))
    {
        let path = format!("{api}/globals/{}?depth=0", global.slug);
        let current = run.original.send(role, &Ask::get(path.clone())).await?;
        if let Some(Value::Object(mut data)) = current.body {
            for key in [
                "id",
                "createdAt",
                "updatedAt",
                "createdBy",
                "updatedBy",
                "globalType",
            ] {
                data.shift_remove(key);
            }
            writer
                .both(Ask::new("POST", path).body(data.into()))
                .await?;
        }
    }
    for ask in run.plan.requests.iter().filter(|ask| ask.method != "GET") {
        writer.both(ask.clone()).await?;
    }
    Ok(())
}
