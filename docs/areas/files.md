# Files

Accepts, checks, resizes, stores and serves uploads.

| | |
| --- | --- |
| Stage | 3 |
| Owns | `crates/files`<br>`crates/images` |
| Starts after | [Write path](write-path.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations) |
| Needed by | [Official plugins](official-plugins.md) |

## Work, in this order

1. Uploads by form, by URL and directly from the browser to the storage.
2. File checks: real type against claimed type, SVG content, names and sizes.
3. Image sizes, crop, focal point and formats, in Rust only.
4. Local disk, S3, Google Cloud Storage and Azure, then Vercel Blob. R2 works through its S3 interface.
5. File versions, range requests and access rules on files.
6. Upload by URL must not reach internal addresses.

## Done when

- Sizes, formats and stored metadata match Payload. Image bytes differ, so the comparison ignores them.
- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `uploads` | 134 | 142 |
| `upload-dynamic` | 49 | 0 |
| `upload-transformers` | 99 | 2 |
| `file-versioning` | 100 | 0 |
| `image-size-options` | 0 | 0 |
| `sizes-to-variants` | 23 | 0 |
| `plugin-cloud-storage` | 99 | 3 |
| `storage-s3` | 109 | 26 |
| `storage-gcs` | 18 | 0 |
| `storage-azure` | 41 | 4 |
| `storage-vercel-blob` | 35 | 5 |
| `storage-r2` | 24 | 4 |

## Watch out

- This area owns the official `plugin-cloud-storage`, because the storage packages are built on it.
- `image`, `zenwebp`, `ravif` and `resvg` build without C when their assembly features are off.

## Read in Payload

- [`packages/payload/src/uploads`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/uploads)
- [`packages/transformer-sharp`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/transformer-sharp)
- [`packages/plugin-cloud-storage`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/plugin-cloud-storage)
- [`packages/storage-s3`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/storage-s3)
