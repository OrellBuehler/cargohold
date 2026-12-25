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

- **There:** uploads by form, by the Local API and from a URL, for create, update, duplicate and delete, with one or many documents. File checks (real type against claimed type, SVG content, PDF, names, sizes and dimensions), free file names, storage on the local disk, and the removal of replaced files after the transaction ends. Files are served with access rules, range requests, versions and handlers. Files can be renamed. Restoring a version brings its files back, or describes them again when they are built on request. Files that older versions of Payload saved are read as they are. A URL must not reach internal addresses, also after a redirect or a name lookup. The panel can paste a URL.
- **Images:** `sharp_transformer()` stands for `@payloadcms/transformer-sharp`, with the same options: image sizes, crop, focal point, trim, formats, and `dynamic(..)` for sizes that a request asks for. Add it with `.upload(UploadConfig::new().transformers([..]))` on the config. Without a transformer Cargohold stores the original only, as Payload does. `UploadTransformer` with `register_upload_variants` is there for an app's own transformers.
- **Uploads in two steps:** the browser asks `/api/upload-instructions` where to send a file, sends it there, and then saves the document with a reference to it. Without a storage provider the file waits in the folder `.payload-staged-uploads` of the collection for up to an hour. With one, `crates/files/src/received.rs` checks the reference and reads only as much of the file as the checks and transformers need.
- **Missing:** cloud storage is not there yet.
- `crates/files/src/plan.rs` decides which transformers run on a file, `run.rs` runs them, `output.rs` names and describes the result. `build.rs` answers requests for files that are built on request. `crates/images/src/transformer.rs` is the image transformer.
- `crates/files/src/address.rs` decides which URLs may be fetched, `fetch.rs` fetches them. HTTPS checks certificates against Mozilla's list, which is built in.

What it does differently from Payload:

- A processing instruction in an SVG ends at the first `?>`, as XML says, and a document type with declarations inside is always unsafe.
- An SVG in an encoding of several bytes per character that is not Unicode, such as Shift_JIS, cannot be read and is refused as unsafe.
- A file fetched from a URL whose server does not say its length is stored with its real size. Payload saves the size 0 and stores no file.
- Fetches ask for uncompressed content. A server that compresses anyway gets its bytes stored as they came.
- Images have the same size and format as in Payload, not the same bytes. A large lossless or transparent WebP file is bigger, and AVIF takes several times as long.
- The kernels `mks2013` and `mks2021` of sharp are refused with 501. PNG files are not interlaced and palettes are not dithered. TIFF files are packed with deflate and carry no colour profile.
- An animated AVIF file becomes a still image. Colour profiles of grey and CMYK images are ignored.
- A transformer returns the new value of `_transforms` instead of changing the document in place, so it cannot change other fields.
- Two transformers that both make a variant may not give it a `generateImageName` function in one and none in the other. Whether two functions are the same is not checked.
- The names of several transformers in an error message are joined with English words in every language.
- The id of a file that waits for its document is not a JSON Web Token. Its form is not part of the interface, only that it goes back unchanged.
- An image that a transformer changed is not written back to the temporary file of the upload. A hook that reads that file sees the original.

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

### Tests that cannot pass as they are

They read what a transformer or hook noted in a JavaScript object, or replace one while they run. These Rust tests in `crates/files/tests/transformers.rs` check the same in their place.

| Payload's test in `upload-transformers` | Rust test |
| --- | --- |
| The working document, on a create and on an update | `stages_get_the_document_with_the_new_file` |
| The phases of a request | `saved_transforms_are_applied_before_those_of_the_request` |
| A change of `_transforms` and hooks, focal point, bulk update | `a_stage_can_set_transforms` |
| Rejected changes of `_transforms`, and a built-in key that nobody claims | `wrong_transforms_of_a_stage_change_nothing` |
| Removal of a group with required fields | None. A transformer cannot change other fields. |
| Rebuild when a claimed key changes | `a_changed_key_starts_again_from_the_original` |
| Name and type of a returned file, a transformer that uses only the file | `the_result_of_a_stage_names_the_file` |
| The seven about `validate` of a declared key | `declared_keys_are_checked_whenever_they_are_given` |
| Options, names of variants, later stages, `canTransform` called once, same size and different bytes | `stages_run_on_each_variant` |
| Source and original of a variant | `variants_are_made_from_the_changed_file_and_the_original` |
| Document changes of the main run and a variant run | `a_variant_run_must_not_change_the_document` |
| Variants that stay or are made again | `only_variants_that_use_a_changed_key_are_made_again`, `a_variant_without_keys_stays_when_only_the_focal_point_changes`, `a_key_of_a_later_stage_makes_the_variant_again` |
| An error of the hook | `a_failing_variant_fails_the_upload` |
| Redirect, no replacement, and the three that end with 500 | `requests_run_through_the_stages` |
| The six read access modes | `reading_and_transforming_a_file_are_checked_apart` |
| Several owners of variants | `only_the_owner_of_a_requested_variant_builds_it` |
| The request's signal | None. In Rust, a request that ends stops its work. |

## Read in Payload

- [`packages/payload/src/uploads`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/uploads)
- [`packages/transformer-sharp`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/transformer-sharp)
- [`packages/plugin-cloud-storage`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/plugin-cloud-storage)
- [`packages/storage-s3`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/storage-s3)
