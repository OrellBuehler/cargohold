use cargohold::{
    BeforeChangeArgs, Delete, DeleteById, Document, DocumentExt, FileToSave, ForgotPassword,
    HandleSchedules, Id, LocalApi, Login, Logout, Operation, QueueJob, Refresh, ResetPassword,
    RestoreGlobalVersion, RestoreVersion, Result, Update, UpdateById, UpdateGlobal, VerifyEmail,
    document, field,
};
use cargohold_files::store_files;
use cargohold_versions::{SaveVersion, save_version};

const TARGETS: &str = "validation-write-targets";

const TARGET_SETTINGS: &str = "validation-write-target-settings";

pub async fn run_write_attempt(args: BeforeChangeArgs) -> Result<Document> {
    if args.operation != Operation::Validate {
        return Ok(args.data);
    }
    let req = &args.req;
    let cms = &req.cms;
    let auth = &cms.operations.auth;
    let id = Id::from(args.data.text("targetID").unwrap_or_default());
    let target = || field("id").equals(id.clone());
    match args.data.text("writeAttempt").unwrap_or_default() {
        "create" => {
            let data = document! { "title": "must not be created" };
            let create = cargohold::Create::new(TARGETS, data).disable_transaction(true);
            cms.create(create.req(req)).await?;
        }
        "delete" => {
            let delete = DeleteById::new(TARGETS, id).disable_transaction(true);
            cms.delete_by_id(delete.req(req)).await?;
        }
        "deleteMany" => {
            let delete = Delete::new(TARGETS).filter(target());
            cms.delete(delete.disable_transaction(true).req(req))
                .await?;
        }
        "forgotPassword" => {
            let data = document! {
                "email": "validation-write-guard-forgot-password@example.com",
            };
            cms.forgot_password(ForgotPassword::new("users", data).req(req))
                .await?;
        }
        "jobsHandleSchedules" => {
            let handle = HandleSchedules::new().all_queues(true);
            cms.handle_schedules(handle.req(req)).await?;
        }
        "jobsQueue" => {
            let queue = QueueJob::new().task("validationWriteGuardProbe");
            cms.queue(queue.req(req)).await?;
        }
        "login" => {
            let data = document! {
                "email": "validation-write-guard-login@example.com",
                "password": "not-the-real-password",
            };
            cms.login(Login::new("users", data).req(req)).await?;
        }
        "logout" => {
            auth.logout(req.clone(), Logout::new("users")).await?;
        }
        "refresh" => {
            auth.refresh(req.clone(), Refresh::new("users")).await?;
        }
        "resetPassword" => {
            let data = document! { "password": "must-not-be-set", "token": "any-token" };
            let reset = ResetPassword::new("users", data).override_access(true);
            cms.reset_password(reset.req(req)).await?;
        }
        "restoreGlobalVersion" => {
            let restore = RestoreGlobalVersion::new(TARGET_SETTINGS, id);
            cms.restore_global_version(restore.req(req)).await?;
        }
        "restoreVersion" => {
            let restore = RestoreVersion::new(TARGETS, id).disable_transaction(true);
            cms.restore_version(restore.req(req)).await?;
        }
        "update" => {
            let data = document! { "title": "must not be updated" };
            let update = UpdateById::new(TARGETS, id, data).disable_transaction(true);
            cms.update_by_id(update.req(req)).await?;
        }
        "updateGlobal" => {
            let data = document! { "title": "must not be updated" };
            cms.update_global(UpdateGlobal::new(TARGET_SETTINGS, data).req(req))
                .await?;
        }
        "updateMany" => {
            let data = document! { "title": "must not be updated" };
            let update = Update::new(TARGETS, data).filter(target());
            cms.update(update.disable_transaction(true).req(req))
                .await?;
        }
        "upload" => {
            let file = FileToSave::new("blocked.txt", "must not be uploaded");
            let collection = cms.collection("validation-uploads")?;
            store_files(req, collection, &mut Document::new(), vec![file]).await?;
        }
        "verifyEmail" => {
            cms.verify_email(VerifyEmail::new("users", "any-token").req(req))
                .await?;
        }
        "version" => {
            let doc = document! { "id": id.clone(), "title": "must not create a version" };
            save_version(req, cms.collection(TARGETS)?, SaveVersion::new(id, doc)).await?;
        }
        _ => {}
    }
    Ok(args.data)
}
