use super::{Kind, Prop, Shape, Signature, Text, asynchronous, prop};
use Kind::{Bool, Count, Enumeration, Function, Or, Skip};

static CLIENT_UPLOAD: Signature = asynchronous("ClientUpload", "bool");
static DOWNLOAD: Signature = asynchronous("s3::Download", "bool");
static FILE_URL: Signature = asynchronous("CloudFile", "Option<String>");

static CLIENT_UPLOADS: Shape = Shape {
    name: "ClientUploads",
    new: &[],
    props: &[prop("access", "access", Function(&CLIENT_UPLOAD))],
};

static SIGNED_DOWNLOADS: Shape = Shape {
    name: "s3::SignedDownloads",
    new: &[],
    props: &[
        prop("expiresIn", "expires_in", Count),
        prop(
            "shouldUseSignedURL",
            "should_use_signed_url",
            Function(&DOWNLOAD),
        ),
    ],
};

static SIGNED_KIND: Kind = Kind::Shape(&SIGNED_DOWNLOADS);
static UPLOADS_KIND: Kind = Kind::Shape(&CLIENT_UPLOADS);

pub static COLLECTION: Shape = Shape {
    name: "CloudCollection",
    new: &[],
    props: &[
        prop("disableLocalStorage", "disable_local_storage", Bool),
        prop(
            "disablePayloadAccessControl",
            "disable_payload_access_control",
            Bool,
        ),
        prop("generateFileURL", "file_url", Function(&FILE_URL)),
        prop("prefix", "prefix", Text),
        prop("signedDownloads", "", Skip),
    ],
};

pub const SIGNED: Prop = prop(
    "signedDownloads",
    "signed_downloads",
    Or(&Bool, &SIGNED_KIND),
);

pub static S3_CREDENTIALS: Shape = Shape {
    name: "s3::Credentials",
    new: &[("accessKeyId", Text), ("secretAccessKey", Text)],
    props: &[prop("sessionToken", "session_token", Text)],
};

static S3_CONFIG: Shape = Shape {
    name: "s3::S3Config",
    new: &[],
    props: &[
        prop("credentials", "credentials", Kind::Shape(&S3_CREDENTIALS)),
        prop("endpoint", "endpoint", Text),
        prop("forcePathStyle", "force_path_style", Bool),
        prop("maxAttempts", "", Skip),
        prop("region", "region", Text),
        prop("requestHandler", "", Skip),
    ],
};

static GCS_ACCOUNT: Shape = Shape {
    name: "gcs::ServiceAccount",
    new: &[("client_email", Text), ("private_key", Text)],
    props: &[
        prop("auth_provider_x509_cert_url", "", Skip),
        prop("auth_uri", "", Skip),
        prop("client_id", "", Skip),
        prop("client_x509_cert_url", "", Skip),
        prop("private_key_id", "", Skip),
        prop("project_id", "", Skip),
        prop("token_uri", "", Skip),
        prop("type", "", Skip),
        prop("universe_domain", "", Skip),
    ],
};

static GCS_CONFIG: Shape = Shape {
    name: "gcs::GcsConfig",
    new: &[],
    props: &[
        prop("apiEndpoint", "api_endpoint", Text),
        prop("credentials", "credentials", Kind::Shape(&GCS_ACCOUNT)),
        prop("keyFilename", "key_file", Text),
        prop("projectId", "", Skip),
    ],
};

const CACHE: Prop = prop("clientCacheKey", "", Skip);
const UPLOADS: Prop = prop("clientUploads", "client_uploads", Or(&Bool, &UPLOADS_KIND));
const COLLECTIONS: Prop = prop("collections", "collection", Kind::CloudCollections);
const ENABLED: Prop = prop("enabled", "enabled", Bool);
const PREFIXES: Prop = prop("useCompositePrefixes", "use_composite_prefixes", Bool);

pub static STORAGES: &[(&str, Shape)] = &[
    (
        "azureStorage",
        Shape {
            name: "AzureStorage",
            new: &[
                ("containerName", Text),
                ("baseURL", Text),
                ("connectionString", Text),
            ],
            props: &[
                CACHE,
                COLLECTIONS,
                ENABLED,
                PREFIXES,
                UPLOADS,
                prop("allowContainerCreate", "allow_container_create", Bool),
                prop(
                    "containerAccess",
                    "container_access",
                    Enumeration(
                        "azure::ContainerAccess",
                        &[
                            ("blob", "Blob"),
                            ("container", "Container"),
                            ("private", "Private"),
                        ],
                    ),
                ),
            ],
        },
    ),
    (
        "gcsStorage",
        Shape {
            name: "GcsStorage",
            new: &[("bucket", Text)],
            props: &[
                CACHE,
                COLLECTIONS,
                ENABLED,
                PREFIXES,
                UPLOADS,
                prop(
                    "acl",
                    "acl",
                    Enumeration("gcs::Acl", &[("Private", "Private"), ("Public", "Public")]),
                ),
                prop("options", "config", Kind::Shape(&GCS_CONFIG)),
            ],
        },
    ),
    (
        "r2Storage",
        Shape {
            name: "R2Storage",
            new: &[],
            props: &[
                COLLECTIONS,
                ENABLED,
                PREFIXES,
                UPLOADS,
                prop("bucket", "", Skip),
                prop("copyCredentials", "", Skip),
            ],
        },
    ),
    (
        "s3Storage",
        Shape {
            name: "S3Storage",
            new: &[("bucket", Text)],
            props: &[
                CACHE,
                COLLECTIONS,
                ENABLED,
                PREFIXES,
                UPLOADS,
                SIGNED,
                prop(
                    "acl",
                    "acl",
                    Enumeration(
                        "s3::Acl",
                        &[("private", "Private"), ("public-read", "PublicRead")],
                    ),
                ),
                prop("config", "config", Kind::Shape(&S3_CONFIG)),
                prop("disableLocalStorage", "", Skip),
            ],
        },
    ),
    (
        "vercelBlobStorage",
        Shape {
            name: "VercelBlobStorage",
            new: &[("token", Text)],
            props: &[
                COLLECTIONS,
                ENABLED,
                PREFIXES,
                UPLOADS,
                prop("access", "", Skip),
                prop("addRandomSuffix", "", Skip),
                prop("cacheControlMaxAge", "cache_control_max_age", Count),
            ],
        },
    ),
];
