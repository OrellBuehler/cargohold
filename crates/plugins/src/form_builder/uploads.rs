use cargohold_contracts::{
    BeforeChangeArgs, Create, DeleteById, Document, DocumentExt, Entity, Error, FieldError, File,
    FindById, Id, Operation, Result, Value, json,
};
use cargohold_js::{Js, Prop, field_error, to_fixed};
use cargohold_local_api::LocalApi;

use super::FormBuilderOptions;

struct UploadField<'a> {
    name: String,
    label: String,
    collection: String,
    mime_types: Vec<String>,
    max_file_size: f64,
    is_multiple: bool,
    is_required: bool,
    args: &'a BeforeChangeArgs,
}

pub(super) async fn handle_uploads(
    options: &FormBuilderOptions,
    forms: &str,
    mut args: BeforeChangeArgs,
) -> Result<Option<Document>> {
    let form_id = args.data.prop("form");
    let Some(Value::Array(submitted)) = args.data.get("submissionData") else {
        return Ok(None);
    };
    if args.operation != Operation::Create || !form_id.is_truthy() {
        return Ok(None);
    }
    let find = FindById::new(forms, form_id.to_id())
        .override_access(true)
        .req(&args.req);
    let Ok(Some(form)) = args.req.cms.find_by_id(find).await else {
        return Ok(None);
    };
    let fields = form.prop("fields");
    let fields = fields.list().into_iter().flatten();
    let fields: Vec<_> = fields
        .filter(|field| field.prop("blockType").is("upload"))
        .map(|field| UploadField::new(field, &args))
        .collect();
    if fields.is_empty() {
        return Ok(None);
    }

    let mut errors = Vec::new();
    let mut created = Vec::new();
    let mut uploads = Vec::new();
    for field in &fields {
        if !options.upload_collections.contains(&field.collection) {
            errors.push(field.error(format!(
                "Upload collection \"{}\" is not configured in this plugin",
                field.collection
            )));
            continue;
        }
        let item = submitted
            .iter()
            .rfind(|item| item.prop("field").is(&field.name));
        let files = args.req.files.get(&field.name);
        let found = match files.filter(|files| !files.is_empty()) {
            Some(files) => field.store(files, &mut created, &mut errors).await,
            None => field.find(item.prop("value"), &mut errors).await,
        };
        if !found.is_empty() {
            uploads.push(json!({ "field": field.name, "value": found }));
        }
    }

    if !errors.is_empty() {
        for (collection, id) in created {
            let delete = DeleteById::new(collection, id)
                .override_access(true)
                .req(&args.req);
            let _ = args.req.cms.delete_by_id(delete).await;
        }
        let collection = Entity::Collection(&args.collection.slug);
        let error = Error::validation(&args.req.i18n, Some(collection), None, errors);
        return Err(error);
    }

    let is_upload = |item: &Value| {
        let mut fields = fields.iter();
        fields.any(|field| item.prop("field").is(&field.name))
    };
    let rest: Vec<_> = submitted
        .iter()
        .filter(|item| !is_upload(item))
        .cloned()
        .collect();
    let mut data = std::mem::take(&mut args.data);
    data.insert("submissionData".into(), rest.into());
    data.insert("submissionUploads".into(), uploads.into());
    Ok(Some(data))
}

impl<'a> UploadField<'a> {
    fn new(field: &Value, args: &'a BeforeChangeArgs) -> Self {
        let name = field.prop("name").to_text();
        let types = field.prop("mimeTypes");
        let types = types.list().into_iter().flatten();
        Self {
            label: field.prop("label").truthy_or(&name).to_text(),
            collection: field.prop("uploadCollection").to_text(),
            mime_types: types.map(|one| one.prop("mimeType").to_text()).collect(),
            max_file_size: field.prop("maxFileSize").to_number(),
            is_multiple: field.prop("multiple").is_truthy(),
            is_required: field.prop("required").is_truthy(),
            name,
            args,
        }
    }

    fn error(&self, message: impl Into<String>) -> FieldError {
        field_error(&self.name, message.into())
    }

    fn problem(&self, mime_type: Option<&str>, size: f64) -> Option<String> {
        let allows = |mime_type: &str| {
            let mut allowed = self.mime_types.iter();
            allowed.any(|allowed| mime_type.starts_with(&allowed.replacen('*', "", 1)))
        };
        if let Some(mime_type) = mime_type
            && !self.mime_types.is_empty()
            && !allows(mime_type)
        {
            return Some(format!(
                "{}: File type \"{mime_type}\" is not allowed. Allowed types: {}",
                self.label,
                self.mime_types.join(", ")
            ));
        }
        if self.max_file_size > 0.0 && size > self.max_file_size {
            let in_megabytes = |size: f64| to_fixed(size / 1024.0 / 1024.0, 2);
            return Some(format!(
                "{}: File size ({}MB) exceeds maximum allowed size ({}MB)",
                self.label,
                in_megabytes(size),
                in_megabytes(self.max_file_size)
            ));
        }
        None
    }

    fn upload(&self, id: impl Into<Value>) -> Value {
        json!({ "relationTo": self.collection, "value": id.into() })
    }

    async fn store(
        &self,
        files: &[File],
        created: &mut Vec<(String, Id)>,
        errors: &mut Vec<FieldError>,
    ) -> Vec<Value> {
        if !self.is_multiple && files.len() > 1 {
            let label = &self.label;
            errors.push(self.error(format!("{label} does not allow multiple files")));
            return Vec::new();
        }
        let mut uploads = Vec::new();
        for file in files {
            if let Some(message) = self.problem(Some(&file.mimetype), file.size as f64) {
                errors.push(self.error(message));
                continue;
            }
            let create = Create::new(self.collection.as_str(), Document::new())
                .file(file.clone())
                .override_access(true)
                .req(&self.args.req);
            match self.args.req.cms.create(create).await {
                Ok(doc) => {
                    let id = doc.prop("id").to_id();
                    created.push((self.collection.clone(), id.clone()));
                    uploads.push(self.upload(id));
                }
                Err(error) => errors.push(self.error(format!(
                    "{}: Failed to upload file - {}",
                    self.label, error.message
                ))),
            }
        }
        uploads
    }

    async fn find(&self, submitted: Option<&Value>, errors: &mut Vec<FieldError>) -> Vec<Value> {
        let submitted = match submitted.filter(|value| value.is_truthy()) {
            Some(value @ (Value::String(_) | Value::Number(_))) => value.to_text(),
            _ => {
                if self.is_required {
                    errors.push(self.error(format!("{} is required", self.label)));
                }
                return Vec::new();
            }
        };
        let ids: Vec<_> = match self.is_multiple {
            true => str::split(&submitted, ',')
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .collect(),
            false if submitted.contains(',') => {
                let label = &self.label;
                errors.push(self.error(format!("{label} does not allow multiple files")));
                return Vec::new();
            }
            false => vec![&submitted],
        };
        let mut uploads = Vec::new();
        for id in ids {
            let find = FindById::new(self.collection.as_str(), id)
                .override_access(true)
                .req(&self.args.req);
            let Ok(Some(file)) = self.args.req.cms.find_by_id(find).await else {
                errors.push(self.error(format!(
                    "{}: File with ID \"{id}\" not found in collection \"{}\"",
                    self.label, self.collection
                )));
                continue;
            };
            let mime_type = file.text("mimeType").filter(|text| !text.is_empty());
            match self.problem(mime_type, file.prop("filesize").to_number()) {
                None => uploads.push(self.upload(file.prop("id").to_id())),
                Some(message) => errors.push(self.error(message)),
            }
        }
        uploads
    }
}
