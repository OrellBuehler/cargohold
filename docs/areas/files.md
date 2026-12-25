# Files

Accepts, checks, resizes, stores and serves uploads.

| | |
| --- | --- |
| Stage | 3 |
| Owns | `crates/files`<br>`crates/images` |
| Starts after | [Write path](write-path.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations) |
| Needed by | [Official plugins](official-plugins.md) |

## State

- **There:** uploads by form, by the Local API and from a URL, for create, update, duplicate and delete, with one or many documents. File checks (real type against claimed type, SVG content, PDF, names, sizes and dimensions), free file names, storage on the local disk, and the removal of replaced files after the transaction ends. Files are served with access rules, range requests, versions and handlers. A URL must not reach internal addresses, also after a redirect or a name lookup. The panel can paste a URL.
- **Missing:** image sizes, crop, focal point, formats and files built on request. There is no transformer yet, and without one Cargohold stores the original only, as Payload does. A crop is refused with 501. Files sent from the browser straight to the storage are refused with 501. Cloud storage is not there yet. Versions of upload collections are refused by [Versions and globals](versions-and-globals.md) until both sides are connected.
- `crates/files/src/address.rs` decides which URLs may be fetched, `fetch.rs` fetches them. HTTPS checks certificates against Mozilla's list, which is built in.

What it does differently from Payload:

- A processing instruction in an SVG ends at the first `?>`, as XML says, and a document type with declarations inside is always unsafe.
- An SVG in an encoding of several bytes per character that is not Unicode, such as Shift_JIS, cannot be read and is refused as unsafe.
- A file fetched from a URL whose server does not say its length is stored with its real size. Payload saves the size 0 and stores no file.
- Fetches ask for uncompressed content. A server that compresses anyway gets its bytes stored as they came.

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
- Payload 4 never resizes SVG files, so `resvg` with its abandoned font crates is not needed.
- Images are read and written by `image` (GIF, JPEG, PNG, TIFF, and reading WebP), `jpeg-encoder`, `gamut-webp` and `gamut-avif`, resized by `fast_image_resize`, and `moxcms` converts colour profiles. None of them needs C. `ravif` depends on the abandoned crate `paste`. `zenwebp` and `zenavif` are under the AGPL, which does not fit the MIT licence.
- `jpeg-encoder` is based in part on the work of the Independent JPEG Group. Their licence asks for this sentence in the documentation of every program that contains it.
- `gamut-webp` 1.0.0 stops with a panic on lossless images and transparency of more than about a million pixels, so the encoder of `image` writes those.

## Read in Payload

- [`packages/payload/src/uploads`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/uploads)
- [`packages/transformer-sharp`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/transformer-sharp)
- [`packages/plugin-cloud-storage`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/plugin-cloud-storage)
- [`packages/storage-s3`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/storage-s3)
