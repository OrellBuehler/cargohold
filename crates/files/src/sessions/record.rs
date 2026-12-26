use cargohold_contracts::{
    Document, Error, Id, Req, ReservedObject, Result, Segment, SegmentedUpload, StoredSegment,
    Value, Where, db, document, field, json,
};
use http::StatusCode;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::plan::Transfer;
use crate::{cleanup::db_context, signed::uuid};

pub const SLUG: &str = "payload-upload-sessions";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Active,
    Cancelled,
    Completed,
    Failed,
    #[default]
    Pending,
}

impl Status {
    pub const OPEN: [&str; 2] = ["pending", "active"];

    pub fn is_open(self) -> bool {
        matches!(self, Self::Active | Self::Pending)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Cancelled => "cancelled",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Pending => "pending",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    #[default]
    Create,
    Update,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadedFile {
    pub filename: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "super::given"
    )]
    pub last_modified: Option<i64>,
    pub mime_type: String,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Place {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc_prefix: Option<String>,
    pub object: Option<ReservedObject>,
    pub provider_state: Option<Document>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Session {
    pub cancel_reason: Option<String>,
    pub collection_slug: String,
    #[serde(rename = "documentID")]
    pub document_id: Option<String>,
    pub error: Option<Value>,
    pub expires_at: String,
    pub file: UploadedFile,
    pub file_references_valid_until: Option<String>,
    pub id: Value,
    pub intent: Option<Value>,
    pub last_activity_at: String,
    pub operation: Action,
    pub staging_cleanup_attempts: Option<i64>,
    pub status: Status,
    pub storage: Place,
    pub storage_completed_at: Option<String>,
    #[serde(rename = "targetID")]
    pub target_id: Option<String>,
    pub transfer: Transfer,
}

pub fn iso_in(milliseconds: i64) -> String {
    let time = Timestamp::now().as_millisecond() + milliseconds;
    let time = Timestamp::from_millisecond(time).unwrap_or(Timestamp::MAX);
    format!("{time:.3}")
}

pub fn is_past(time: &str) -> bool {
    let time = time.parse::<Timestamp>();
    time.is_ok_and(|time| time <= Timestamp::now())
}

pub fn reservation_key(collection: &str, filename: Option<&str>) -> Result<String> {
    Ok(match filename {
        Some(filename) => format!("{collection}/{filename}"),
        None => format!("unreserved/{}", uuid()?),
    })
}

pub fn is_open() -> Where {
    field("status").is_in(Status::OPEN.map(Value::from).to_vec())
}

pub fn is_free(name: &str) -> Where {
    Where::any_of([
        field(name).exists(false),
        field(name).equals(Value::Null),
        field(name).less_than(iso_in(0)),
    ])
}

pub async fn change_if(
    req: &Req,
    id: &Value,
    conditions: impl IntoIterator<Item = Where>,
    mut data: Document,
) -> Result<Option<Session>> {
    data.insert("updatedAt".into(), iso_in(0).into());
    let conditions = [field("id").equals(id.clone())]
        .into_iter()
        .chain(conditions);
    let update = db::UpdateOne::new(SLUG, data)
        .filter(Where::all_of(conditions))
        .options(document! { "atomic": true });
    let changed = req.cms.db.update_one(&db_context(req), update).await?;
    changed.map(Session::read).transpose()
}

impl Session {
    pub fn read(doc: Document) -> Result<Self> {
        Ok(serde_json::from_value(doc.into())?)
    }

    pub async fn change(&self, req: &Req, mut data: Document) -> Result<Self> {
        data.insert("updatedAt".into(), iso_in(0).into());
        let id = Id::from_value(&self.id).unwrap_or_default();
        let update = db::UpdateOne::new(SLUG, data).id(id);
        let changed = req.cms.db.update_one(&db_context(req), update).await?;
        Self::read(changed.ok_or_else(|| Error::not_found(&req.i18n))?)
    }

    pub async fn change_open(&self, req: &Req, data: Document) -> Result<Self> {
        let changed = change_if(req, &self.id, [is_open()], data).await?;
        changed.ok_or_else(|| Error::api("This upload is no longer active.", StatusCode::CONFLICT))
    }

    pub async fn end(&self, req: &Req, mut data: Document) -> Result<Self> {
        data.extend(document! {
            "finalizingUntil": null,
            "intent": null,
            "reservationKey": reservation_key("", None)?,
        });
        self.change(req, data).await
    }

    pub async fn record_error(&self, req: &Req, error: &Error, can_retry: bool) -> Result<Self> {
        let attempts = self
            .error
            .as_ref()
            .and_then(|error| error["attempts"].as_i64());
        let message = match error.is_public {
            true => &error.message,
            false => "The upload could not be completed.",
        };
        let error = json!({
            "attempts": attempts.unwrap_or(0) + 1,
            "message": message,
            "retryable": can_retry,
        });
        self.change(req, document! { "error": error }).await
    }

    pub fn check_open(&self) -> Result<()> {
        if !self.status.is_open() {
            let message = format!("This upload is {}.", self.status.name());
            return Err(Error::api(message, StatusCode::CONFLICT));
        }
        match is_past(&self.expires_at) {
            true => Err(Error::api("This upload has expired.", StatusCode::GONE)),
            false => Ok(()),
        }
    }

    pub fn upload<'a>(&'a self, req: &'a Req) -> Option<SegmentedUpload<'a>> {
        Some(SegmentedUpload {
            req,
            object: self.storage.object.as_ref()?,
            state: self.storage.provider_state.as_ref()?,
        })
    }

    pub fn started_upload<'a>(&'a self, req: &'a Req) -> Result<SegmentedUpload<'a>> {
        self.upload(req).ok_or_else(|| {
            let message = "Upload storage has not been initiated.";
            Error::api(message, StatusCode::CONFLICT)
        })
    }

    pub fn missing(&self, stored: &[StoredSegment]) -> Vec<Segment> {
        let is_stored = |segment: &Segment| {
            let mut found = stored.iter().rev();
            let found = found.find(|stored| stored.number == segment.number);
            found.is_some_and(|stored| stored.size == segment.end - segment.start)
        };
        let segments = self.transfer.segments.iter();
        segments
            .filter(|segment| !is_stored(segment))
            .copied()
            .collect()
    }

    pub fn has_valid_references(&self) -> bool {
        let until = self.file_references_valid_until.as_deref();
        until.is_some_and(|until| !is_past(until))
    }

    pub fn public(&self, stored: &[StoredSegment]) -> Value {
        let missing = self.missing(stored);
        let numbers = self.transfer.segments.iter().map(|segment| segment.number);
        let completed: Vec<_> = numbers
            .filter(|number| missing.iter().all(|segment| segment.number != *number))
            .collect();
        let mut file = self.file.clone();
        if let Some(object) = &self.storage.object {
            file.filename.clone_from(&object.filename);
        }
        json!({
            "id": self.id,
            "cancelReason": self.cancel_reason,
            "collectionSlug": self.collection_slug,
            "completedSegments": completed,
            "documentID": self.document_id,
            "error": self.error,
            "expiresAt": self.expires_at,
            "file": serde_json::to_value(file).unwrap_or_default(),
            "hasIntent": self.intent.is_some(),
            "isStorageComplete": self.storage_completed_at.is_some(),
            "lastActivityAt": self.last_activity_at,
            "operation": self.operation,
            "status": self.status,
            "targetID": self.target_id,
            "transfer": self.transfer,
        })
    }
}
