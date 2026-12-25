use std::{
    collections::{HashMap, VecDeque},
    future::poll_fn,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::{
        Poll::{Pending, Ready},
        Waker,
    },
};

use async_trait::async_trait;
use cargohold_contracts::{
    DataLoader, Document, DocumentExt, Error, FallbackLocale, Find, Id, IdType, Load, Locale, Page,
    Req, Result, TransactionId, User, Value, field, json,
};
use indexmap::{IndexMap, IndexSet};
use tokio::sync::OnceCell;

use crate::join::tick;

const QUIET_TICKS: usize = 10;

#[derive(Default)]
pub struct Loader {
    state: Mutex<State>,
    pages: Mutex<HashMap<String, Arc<OnceCell<Page>>>>,
}

#[derive(Default)]
struct State {
    batches: IndexMap<String, Batch>,
    requested: usize,
    is_driven: bool,
    wakers: Vec<Waker>,
}

struct Batch {
    load: Load,
    scope: Scope,
    queued: IndexSet<Id>,
    slots: HashMap<Id, Slot>,
}

#[derive(Clone)]
struct Scope {
    transaction: Option<TransactionId>,
    user: Option<User>,
    locale: Option<Locale>,
    fallback_locale: Option<FallbackLocale>,
}

#[derive(Clone)]
enum Slot {
    Waiting,
    Loaded(Option<Arc<Document>>),
    Failed(Arc<Error>),
}

struct Driving<'a>(&'a Loader);

struct Running<'a> {
    loader: &'a Loader,
    batches: VecDeque<(String, Load, Scope, IndexSet<Id>)>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn scope_key(req: &Req) -> Value {
    json!([
        req.transaction.as_ref().map(TransactionId::as_str),
        req.user
            .as_ref()
            .map(|user| (user.collection(), user.get("id"))),
        req.locale,
        req.fallback_locale,
    ])
}

fn copy(error: &Error) -> Error {
    let mut copy = Error::api(error.message.clone(), error.status);
    copy.name = error.name.clone();
    copy.data = error.data.clone();
    copy.is_public = error.is_public;
    copy
}

impl State {
    fn wake(&mut self) {
        for waker in self.wakers.drain(..) {
            waker.wake();
        }
    }

    fn has_queued(&self) -> bool {
        self.batches.values().any(|batch| !batch.queued.is_empty())
    }
}

impl Drop for Driving<'_> {
    fn drop(&mut self) {
        let mut state = lock(&self.0.state);
        state.is_driven = false;
        state.wake();
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let mut state = lock(&self.loader.state);
        for (key, _, _, ids) in self.batches.drain(..) {
            if let Some(batch) = state.batches.get_mut(&key) {
                batch.queued.extend(ids);
            }
        }
        state.wake();
    }
}

impl Loader {
    fn request(&self, req: &Req, load: Load) -> (String, Id) {
        let id = load.id.clone();
        let load = Load {
            id: Id::default(),
            ..load
        };
        let key = json!([load, scope_key(req)]).to_string();
        let mut state = lock(&self.state);
        let batch = state.batches.entry(key.clone()).or_insert_with(|| Batch {
            load,
            scope: Scope {
                transaction: req.transaction.clone(),
                user: req.user.clone(),
                locale: req.locale.clone(),
                fallback_locale: req.fallback_locale.clone(),
            },
            queued: IndexSet::new(),
            slots: HashMap::new(),
        });
        if !batch.slots.contains_key(&id) {
            batch.slots.insert(id.clone(), Slot::Waiting);
            batch.queued.insert(id.clone());
            state.requested += 1;
        }
        (key, id)
    }

    async fn wait(&self, key: &str, id: &Id) -> Option<Slot> {
        poll_fn(|cx| {
            let mut state = lock(&self.state);
            let slot = state.batches.get(key).and_then(|batch| batch.slots.get(id));
            match slot {
                Some(Slot::Waiting) => {}
                slot => return Ready(slot.cloned()),
            }
            if !state.is_driven && state.has_queued() {
                state.is_driven = true;
                return Ready(Some(Slot::Waiting));
            }
            if !state.wakers.iter().any(|waker| waker.will_wake(cx.waker())) {
                state.wakers.push(cx.waker().clone());
            }
            Pending
        })
        .await
    }

    async fn drive(&self, req: &Req) {
        let driving = Driving(self);
        let mut requested = 0;
        let mut quiet = 0;
        while quiet < QUIET_TICKS {
            let now = lock(&self.state).requested;
            quiet = if now == requested { quiet + 1 } else { 0 };
            requested = now;
            tick().await;
        }
        let batches = lock(&self.state)
            .batches
            .iter_mut()
            .filter(|(_, batch)| !batch.queued.is_empty())
            .map(|(key, batch)| {
                let ids = std::mem::take(&mut batch.queued);
                (key.clone(), batch.load.clone(), batch.scope.clone(), ids)
            })
            .collect();
        let mut running = Running {
            loader: self,
            batches,
        };
        drop(driving);

        while let Some((key, load, scope, ids)) = running.batches.front() {
            let docs = fetch(req, load, scope, ids).await;
            let mut state = lock(&self.state);
            if let Some(batch) = state.batches.get_mut(key) {
                let missing = match docs {
                    Ok(docs) => {
                        batch.slots.extend(docs);
                        Slot::Loaded(None)
                    }
                    Err(error) => Slot::Failed(Arc::new(error)),
                };
                for id in ids {
                    if let Some(slot @ Slot::Waiting) = batch.slots.get_mut(id) {
                        *slot = missing.clone();
                    }
                }
            }
            state.wake();
            drop(state);
            running.batches.pop_front();
        }
    }
}

async fn fetch(
    req: &Req,
    load: &Load,
    scope: &Scope,
    ids: &IndexSet<Id>,
) -> Result<Vec<(Id, Slot)>> {
    let collection = req.cms.collection(&load.collection)?;
    let default_type = req.cms.db.default_id_type();
    let id_type = collection.custom_id_type.unwrap_or(default_type);
    let ids: Vec<_> = ids
        .iter()
        .filter(|id| matches!(id, Id::Number(_)) == (id_type == IdType::Number))
        .cloned()
        .map(Value::from)
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let req = req.with(|req| {
        let scope = scope.clone();
        req.transaction = scope.transaction;
        req.user = scope.user;
        req.locale = scope.locale;
        req.fallback_locale = scope.fallback_locale;
    });
    let mut args = Find::new(load.collection.as_str())
        .filter(field("id").is_in(ids))
        .disable_errors(true)
        .draft(load.draft)
        .override_access(load.override_access)
        .pagination(false)
        .show_hidden_fields(load.show_hidden_fields)
        .trash(collection.trash);
    args.current_depth = load.current_depth;
    args.depth = load.depth;
    args.populate = load.populate.clone();
    args.select = load.select.clone();
    if let Some(select) = args.select.as_mut().filter(|_| collection.trash) {
        select.0.insert("deletedAt".into(), true.into());
    }
    let page = req.cms.operations.read.find(req.clone(), args).await?;
    Ok(page
        .docs
        .into_iter()
        .filter_map(|doc| Some((doc.id()?, Slot::Loaded(Some(Arc::new(doc))))))
        .collect())
}

#[async_trait]
impl DataLoader for Loader {
    async fn load(&self, req: &Req, args: Load) -> Result<Option<Document>> {
        let (key, id) = self.request(req, args);
        loop {
            match self.wait(&key, &id).await {
                Some(Slot::Waiting) => self.drive(req).await,
                Some(Slot::Loaded(doc)) => return Ok(doc.map(Arc::unwrap_or_clone)),
                Some(Slot::Failed(error)) => return Err(copy(&error)),
                None => return Ok(None),
            }
        }
    }

    async fn find(&self, req: &Req, args: Find) -> Result<Page> {
        let key = json!([args, scope_key(req)]).to_string();
        let page = lock(&self.pages).entry(key).or_default().clone();
        page.get_or_try_init(|| req.cms.operations.read.find(req.clone(), args))
            .await
            .cloned()
    }
}
