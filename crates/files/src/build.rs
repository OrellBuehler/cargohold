use std::sync::{Arc, Mutex, PoisonError};

use cargohold_contracts::{
    Body, Document, DocumentExt, Error, Function, Id, Response, Result, TransformPurpose,
    TransformRequestArgs, TransformedRequest, Upload, Value,
};
use http::{
    HeaderMap, HeaderValue,
    header::{
        ACCESS_CONTROL_ALLOW_CREDENTIALS, ACCESS_CONTROL_ALLOW_HEADERS,
        ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN, CONTENT_LENGTH,
        CONTENT_SECURITY_POLICY, CONTENT_TYPE,
    },
};
use tracing::error;
use url::form_urlencoded;

use crate::{
    names::is_xml_type,
    plan::{Planner, Stage, can_build, contract_error, uncovered},
    serve::{POLICY, Request, Served, change_headers},
    stored::is_built_on_request,
    variants::{owner_of, owners},
};

struct RequestedFile {
    is_built: bool,
    mime_type: String,
    name: String,
    variant: Option<String>,
}

impl RequestedFile {
    fn new(doc: &Document, filename: &str) -> Self {
        let text = |doc: Option<&Document>, name: &str| {
            let text = doc?.text(name).filter(|text| !text.is_empty());
            text.map(str::to_owned)
        };
        let original = doc.get("original").and_then(Value::as_object);
        if doc.text("filename") != Some(filename) {
            let has_name = |doc: &Document| doc.text("filename") == Some(filename);
            if let Some(mime_type) = text(original.filter(|one| has_name(one)), "mimeType") {
                return Self {
                    is_built: false,
                    mime_type,
                    name: filename.into(),
                    variant: None,
                };
            }
            let variants = doc.get("variants").and_then(Value::as_object);
            let mut variants = variants.into_iter().flatten();
            let variant = variants.find_map(|(name, entry)| {
                let entry = entry.as_object().filter(|entry| has_name(entry));
                Some((name, entry?))
            });
            if let Some((name, entry)) = variant {
                let mime_type = entry
                    .text("mimeType")
                    .or(original.and_then(|one| one.text("mimeType")));
                return Self {
                    is_built: is_built_on_request(entry),
                    mime_type: mime_type
                        .or(doc.text("mimeType"))
                        .unwrap_or_default()
                        .into(),
                    name: filename.into(),
                    variant: Some(name.clone()),
                };
            }
        }
        Self {
            is_built: is_built_on_request(doc),
            mime_type: text(Some(doc), "mimeType").unwrap_or_default(),
            name: text(Some(doc), "filename").unwrap_or_default(),
            variant: None,
        }
    }
}

enum Access {
    Allowed(Option<Document>),
    Refused,
}

type Stages<'a> = Vec<(TransformPurpose, Stage<'a>)>;

#[derive(Clone, Default)]
struct Slot(Arc<Mutex<Option<Response>>>);

impl Slot {
    fn put(&self, response: Option<Response>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = response;
    }

    fn take(&self) -> Option<Response> {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        slot.take()
    }
}

#[derive(Clone, Default)]
struct Calls(Arc<Mutex<bool>>);

impl Calls {
    fn was_called(&self) -> bool {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, getter: &str) -> Result<()> {
        let mut was_called = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if std::mem::replace(&mut was_called, true) {
            return Err(contract_error(format!(
                "A transformer stage attempted to call {getter} more than once."
            )));
        }
        Ok(())
    }
}

impl Request {
    async fn access(&self, is_transform: bool, id: Option<&Id>) -> Result<Access> {
        let mut request = self.clone();
        if is_transform {
            request.req = self.req.with(|parts| parts.is_file_transform = true);
        }
        match request.check_access(id.cloned()).await {
            Ok(doc) => Ok(Access::Allowed(doc)),
            Err(error) if error.name == "Forbidden" => Ok(Access::Refused),
            Err(error) => Err(error),
        }
    }

    fn has_own_parameters(&self) -> bool {
        let query = self.req.uri.query().unwrap_or_default();
        let mut names = form_urlencoded::parse(query.as_bytes()).map(|(name, _)| name);
        names.any(|name| !["original", "prefix", "version"].contains(&&*name))
    }

    pub async fn build(&self, upload: &Upload, version: Option<Document>) -> Result<Response> {
        let Self {
            collection, req, ..
        } = self;
        let is_version = version.is_some();
        let found = match version {
            Some(doc) => Some(doc),
            None => self.find(None).await?,
        };
        let refused = || Error::forbidden(&req.i18n);
        let Some(found) = found else {
            for is_transform in [true, false] {
                if let Access::Refused = self.access(is_transform, None).await? {
                    return Err(refused());
                }
            }
            return Err(Error::not_found(&req.i18n));
        };
        let original = found.get("original").and_then(Value::as_object);
        let has_name = |doc: &Document| doc.text("filename") == Some(&*self.filename);
        let is_name_of_original = original.is_some_and(has_name);
        let is_original = is_name_of_original && (self.is_original || !has_name(&found));
        let has_no_query = req.uri.query().is_none_or(str::is_empty);
        if is_original || is_name_of_original && !is_built_on_request(&found) && has_no_query {
            let doc = match self.access(false, None).await? {
                Access::Allowed(doc) => doc.unwrap_or(found),
                Access::Refused => return Err(refused()),
            };
            let served = Served {
                is_original,
                ..self.served(Some(&doc))
            };
            return self.respond(upload, served).await;
        }

        let (doc, stages) = self.authorize(upload, found, is_version).await?;
        let doc = Arc::new(doc);
        let file = RequestedFile::new(&doc, &self.filename);
        let original = doc.get("original").and_then(Value::as_object);
        let original = original
            .and_then(|one| one.text("filename"))
            .unwrap_or_default();
        let has_original = !original.is_empty();
        let original = match has_original {
            true => original,
            false => doc.text("filename").unwrap_or_default(),
        };
        let (stored, is_original) = match file.is_built {
            true => (original, has_original),
            false => (&*self.filename, false),
        };

        let slot = Slot::default();
        let mut current: Option<Response> = None;
        let unbuilt = || {
            contract_error(format!(
                "No transformer built \"{}\", which has no stored file. A stage that applies its saved \
                 transforms must return a response.",
                file.name
            ))
        };
        let run = async {
            for (purpose, stage) in stages {
                let is_override = purpose == TransformPurpose::RequestOverride;
                if is_override && file.is_built && current.is_none() {
                    return Err(unbuilt());
                }
                let Some(handle) = &stage.transformer.handle_request else {
                    continue;
                };
                slot.put(current.take());
                let calls = Calls::default();
                let source = self.getter("getSourceFile", &doc, stored, is_original);
                let source = with_slot(source, &slot, &calls);
                let args = TransformRequestArgs {
                    req: req.clone(),
                    collection_slug: collection.slug.clone(),
                    doc: doc.clone(),
                    document_id: doc.get("id").cloned().unwrap_or_default(),
                    filename: file.name.clone(),
                    mime_type: file.mime_type.clone(),
                    options: stage.options,
                    original_doc: doc.clone(),
                    original_file: self.getter("getOriginalFile", &doc, original, has_original),
                    source_file: source,
                    variant_name: file.variant.clone(),
                };
                let TransformedRequest {
                    is_complete,
                    response,
                } = handle.call(args).await?;
                if response.is_none() && calls.was_called() {
                    return Err(contract_error(
                        "A transformer that consumes its source must return a response.",
                    ));
                }
                current = response.or_else(|| slot.take());
                if is_complete && current.is_some() {
                    return Ok(current.take());
                }
            }
            if file.is_built && current.is_none() {
                return Err(unbuilt());
            }
            Ok(current.take())
        };
        match run.await {
            Ok(Some(response)) => finish(upload, response),
            Ok(None) => {
                let served = Served {
                    doc: Some(&doc),
                    filename: stored,
                    is_original,
                    is_source: false,
                };
                self.respond(upload, served).await
            }
            Err(error) => {
                error!("Error running the file transformer pipeline: {error}");
                Err(error)
            }
        }
    }

    fn getter(
        &self,
        name: &'static str,
        doc: &Arc<Document>,
        filename: &str,
        is_original: bool,
    ) -> Function<(), Response> {
        let (request, doc, filename) = (self.clone(), doc.clone(), filename.to_owned());
        let calls = Calls::default();
        Function::new(move |()| {
            let (request, doc, filename) = (request.clone(), doc.clone(), filename.clone());
            let is_first = calls.add(name);
            async move {
                is_first?;
                let upload = request.collection.upload.get().cloned().unwrap_or_default();
                let served = Served {
                    doc: Some(&doc),
                    filename: &filename,
                    is_original,
                    is_source: true,
                };
                request.respond(&upload, served).await
            }
        })
    }

    async fn authorize<'a>(
        &'a self,
        upload: &'a Upload,
        found: Document,
        is_version: bool,
    ) -> Result<(Document, Stages<'a>)> {
        let id = found.id().filter(|_| is_version);
        let file = RequestedFile::new(&found, &self.filename);
        let planner = Planner {
            collection: &self.collection,
            doc: Arc::default(),
            document_id: None,
            req: &self.req,
        };
        let has_stages = planner.has_request_stages(&file.mime_type);
        let mut is_transform = has_stages && (!is_version || self.has_own_parameters());
        let mut access = self.access(is_transform, id.as_ref()).await?;
        if matches!(access, Access::Refused) && is_transform {
            is_transform = false;
            access = self.access(is_transform, id.as_ref()).await?;
        }
        let refused = || Error::forbidden(&self.req.i18n);
        let Access::Allowed(allowed) = access else {
            return Err(refused());
        };
        let is_other = |doc: &Document, than: &Document| doc.get("id") != than.get("id");
        let doc = match allowed {
            Some(allowed) if !is_version && is_other(&allowed, &found) => allowed,
            _ => found,
        };
        let planner = Planner {
            doc: Arc::new(doc.clone()),
            document_id: doc.get("id").cloned(),
            ..planner
        };
        let stages = self.stages(upload, &planner, is_version).await?;
        let is_override = |(purpose, _): &_| *purpose == TransformPurpose::RequestOverride;
        let needs_transform = stages.iter().any(is_override);
        if needs_transform != is_transform {
            match self.access(needs_transform, id.as_ref()).await? {
                Access::Allowed(Some(allowed)) if is_other(&allowed, &doc) => return Err(refused()),
                Access::Allowed(_) => {}
                Access::Refused => return Err(refused()),
            }
        }
        Ok((doc, stages))
    }

    async fn stages<'a>(
        &self,
        upload: &Upload,
        planner: &Planner<'a>,
        is_version: bool,
    ) -> Result<Stages<'a>> {
        let doc = &planner.doc;
        let file = RequestedFile::new(doc, &self.filename);
        let mime_type = &file.mime_type;
        let mut stages = Vec::new();
        if file.is_built {
            let purpose = TransformPurpose::PersistedDefault;
            let mut planned = planner.request_stages(mime_type, purpose).await?;
            let transforms = doc.get("_transforms").unwrap_or(&Value::Null);
            let problems = uncovered(&planned, transforms).into_iter();
            let problems: Vec<_> = problems
                .map(|(path, message)| format!("{path}: {message}"))
                .collect();
            if !problems.is_empty() {
                return Err(Error::internal(format!(
                    "Cannot apply the saved transforms. {}",
                    problems.join(" ")
                )));
            }
            if let Some(variant) = &file.variant {
                let owner = owner_of(upload, mime_type, variant);
                let is_known = upload.variants.iter().any(|one| one.name == *variant);
                let is_buildable = is_known
                    && owner
                        .is_some_and(|owner| can_build(&planned, transforms, Some(&owner.slug)));
                if is_version && !is_buildable {
                    return Err(Error::internal(format!(
                        "No configured transformer can build historical size \"{variant}\"."
                    )));
                }
                let others = owners(upload, mime_type);
                let others: Vec<_> = others
                    .filter(|owner| !owner.variant_names.contains(variant))
                    .map(|owner| &owner.slug)
                    .collect();
                planned.retain(|stage| {
                    !others.contains(&&stage.transformer.slug) || !stage.claims.is_empty()
                });
            }
            stages.extend(planned.into_iter().map(|stage| (purpose, stage)));
        }
        let purpose = TransformPurpose::RequestOverride;
        let planned = planner.request_stages(mime_type, purpose).await?;
        stages.extend(planned.into_iter().map(|stage| (purpose, stage)));
        Ok(stages)
    }
}

fn with_slot(getter: Function<(), Response>, slot: &Slot, calls: &Calls) -> Function<(), Response> {
    let (slot, calls) = (slot.clone(), calls.clone());
    Function::new(move |()| {
        let is_first = calls.add("getSourceFile");
        let (getter, slot) = (getter.clone(), slot.clone());
        async move {
            is_first?;
            match slot.take() {
                Some(response) => Ok(response),
                None => getter.call(()).await,
            }
        }
    })
}

fn finish(upload: &Upload, mut response: Response) -> Result<Response> {
    let is_xml = |headers: &HeaderMap| {
        let mime_type = headers
            .get(CONTENT_TYPE)
            .and_then(|kind| kind.to_str().ok());
        mime_type.is_some_and(is_xml_type)
    };
    let headers = std::mem::take(response.headers_mut());
    let was_xml = is_xml(&headers);
    let mut headers = change_headers(upload, headers);
    if was_xml || is_xml(&headers) {
        headers.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(POLICY));
    }
    for name in [
        ACCESS_CONTROL_ALLOW_METHODS,
        ACCESS_CONTROL_ALLOW_HEADERS,
        ACCESS_CONTROL_ALLOW_ORIGIN,
        ACCESS_CONTROL_ALLOW_CREDENTIALS,
    ] {
        headers.remove(name);
    }
    if let (Body::Bytes(bytes), true) = (response.body(), headers.contains_key(CONTENT_LENGTH)) {
        headers.insert(CONTENT_LENGTH, bytes.len().into());
    }
    *response.headers_mut() = headers;
    Ok(response)
}
