use cargohold::{Collection, Upload, document};

pub fn admin_upload_control() -> Collection {
    Collection::new("admin-upload-control")
        .upload(
            Upload::new()
                .static_dir("collections/AdminUploadControl/test/uploads/media")
                .admin(document! {
                    "components": {
                        "controls": [
                            "/collections/AdminUploadControl/components/UploadControl/index.js#UploadControlRSC",
                        ],
                        "toolbarActions": [
                            "/collections/AdminUploadControl/components/ToolbarAction/index.js#ToolbarAction",
                        ],
                    },
                }),
        )
        .versions(false)
}
