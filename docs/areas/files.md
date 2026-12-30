# Files

Accepts, checks, resizes, stores and serves uploads.

| | |
| --- | --- |
| Stage | 3 |
| Owns | `crates/files`<br>`crates/images`<br>`crates/cloud-storage` |
| Starts after | [Write path](write-path.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations) |
| Needed by | [Official plugins](official-plugins.md) |

## State

- **There:** uploads by form, by the Local API and from a URL, for create, update, duplicate and delete, with one or many documents. File checks (real type against claimed type, SVG content, PDF, names, sizes and dimensions), free file names, storage on the local disk, and the removal of replaced files after the transaction ends. Files are served with access rules, range requests, versions and handlers. Files can be renamed. Restoring a version brings its files back, or describes them again when they are built on request. Files that older versions of Payload saved are read as they are. A URL must not reach internal addresses, also after a redirect or a name lookup. The panel can paste a URL.
- **Images:** `sharp_transformer()` stands for `@payloadcms/transformer-sharp`, with the same options: image sizes, crop, focal point, trim, formats, and `dynamic(..)` for sizes that a request asks for. Add it with `.upload(UploadConfig::new().transformers([..]))` on the config. Without a transformer Cargohold stores the original only, as Payload does. `UploadTransformer` with `register_upload_variants` is there for an app's own transformers.
- **Uploads in two steps:** the browser asks `/api/upload-instructions` where to send a file, sends it there, and then saves the document with a reference to it. Without a storage provider the file waits in the folder `.payload-staged-uploads` of the collection for up to an hour. With one, `crates/files/src/received.rs` checks the reference and reads only as much of the file as the checks and transformers need.
- **Cloud storage:** `CloudStorage` stands for `@payloadcms/plugin-cloud-storage`. It keeps the files of chosen collections through an app's own `CloudAdapter` or one of the five in `crates/cloud-storage`: `S3Storage`, `GcsStorage`, `AzureStorage`, `VercelBlobStorage` and `R2Storage`, all in `cargohold::storage`. Each file lies in a folder with a random name, so a new upload never overwrites an older one, and versions keep their files until the last one that names them is gone. The browser can send files straight to the provider.
- **Upload sessions:** all five take large files from the browser in segments. `crates/files/src/sessions` plans the segments, keeps the session in the collection `payload-upload-sessions`, and removes what stays behind. An upload can go on after a break.
- `crates/files/src/plan.rs` decides which transformers run on a file, `run.rs` runs them, `output.rs` names and describes the result. `build.rs` answers requests for files that are built on request. `crates/images/src/transformer.rs` is the image transformer.
- `crates/files/src/address.rs` decides which URLs may be fetched, `fetch.rs` fetches them. HTTPS checks certificates against Mozilla's list, which is built in.
- `crates/files/src/store.rs` stands between the operations and the place of the files, on the disk or with a provider. `cloud/` is the plugin. The providers use the HTTP client in `client.rs` and sign their own requests, so no library of a provider is needed.

What it does differently from Payload:

- A processing instruction in an SVG ends at the first `?>`, as XML says, and a document type with declarations inside is always unsafe.
- An SVG in an encoding of several bytes per character that is not Unicode, such as Shift_JIS, cannot be read and is refused as unsafe.
- A file fetched from a URL whose server does not say its length is stored with its real size. Payload saves the size 0 and stores no file.
- Fetches ask for uncompressed content. A server that compresses anyway gets its bytes stored as they came.
- Images have the same size and format as in Payload, not the same bytes. For the same `quality`, WebP files have the size and quality of Payload's, and AVIF files have the size with slightly less detail. The `preset` of WebP is checked but changes nothing.
- **Size of turned photos:** many phones save a photo on its side and note in its EXIF data how to turn it. `width`, `height`, `original.width` and `original.height` of such a JPEG or PNG file are those of the upright picture, as every browser shows it. Payload saves the size on its side, so a photo with 4000 × 3000 stored pixels has 4000 × 3000 there and 3000 × 4000 here. This is on purpose: a saved crop is measured in the size of the original, and the panel shows a saved crop with the help of that size. With the size on its side, Payload cuts such a crop in the wrong place or refuses it. The stored file itself stays as it was uploaded in both.
- **Turned photos from Payload** keep the size that Payload saved until someone crops them again. A crop that is already saved stays as it is. WebP and TIFF files with a rotation keep Payload's behaviour, because Chrome does not turn them.
- An animated image does not become AVIF: a size with that format is left out, and a file with that format in `formatOptions` keeps its own. As JPEG, PNG or TIFF it becomes its first frame. Payload puts all frames below each other into one tall image, and fails when that is too tall for AVIF.
- `SharpCollection::resize_after_crop(true)` applies `resizeOptions` with `withoutEnlargement` after a crop too. Without it a crop keeps the full resolution of the photo, as in Payload.
- When an upload fails, `error.source` in an `afterError` hook has the reason. The answer to the client stays the same as Payload's.
- The kernels `mks2013` and `mks2021` of sharp are refused with 501. PNG files are not interlaced and palettes are not dithered. TIFF files are packed with deflate and carry no colour profile. BigTIFF files, and TIFF files with Lab colours or packed with WebP, Zstandard or the old JPEG method of 1992, cannot be read. An upload that has to resize or convert one is refused with 400. TIFF files with floating-point colours come out darker.
- An AVIF file with an animation becomes a still image. Colour profiles of grey and CMYK images are ignored.
- A transformer returns the new value of `_transforms` instead of changing the document in place, so it cannot change other fields.
- Two transformers that both make a variant may not give it a `generateImageName` function in one and none in the other. Whether two functions are the same is not checked.
- The names of several transformers in an error message are joined with English words in every language.
- The id of a file that waits for its document is not a JSON Web Token. Its form is not part of the interface, only that it goes back unchanged.
- An image that a transformer changed is not written back to the temporary file of the upload. A hook that reads that file sees the original.

With cloud storage:

- One adapter can serve several collections. It has to be able to copy, because renaming and restoring need that.
- What an upload answers is saved together with the document. Payload saves it with a second update, so its `afterChange` hooks run twice, it keeps a second version, and with `locale=all` it publishes a draft. As in Payload, the answer then names related documents by ID.
- Files go to the provider only, never also to the local disk.
- A copy of a public file has the size of the file, also when the provider names no length. Payload then saves the size 0, no variants and one file for both the copy and its original.
- `localhost` may be fetched without checks only when `NODE_ENV` is `development` or `test`.
- **S3:** signed downloads are valid for 7200 seconds unless set. There are no checksum headers, so buckets with Object Lock do not work. Credentials come from the options or the environment, not from the shared file of AWS.
- **Google Cloud Storage:** key files of the type `external_account` are refused. Large files go up in parts of 48 MiB.
- **Azure:** files go up in blocks of 16 MiB. Without an account key the browser cannot upload.
- **Vercel Blob:** a request that fails is not repeated. A file that disappears while it is read answers 404, other failures 500. Payload answers 204 to both.
- **R2:** Cargohold does not run as a Worker, so R2 is used through its S3 interface, with credentials instead of a binding. Files and segments from the browser go straight to the bucket, which needs a CORS rule.

### Photos and videos without metadata

Phones and cameras write into a photo or video where it was taken. Cargohold and Payload keep the original as it was uploaded, and everyone who may read the document can download it. `Upload::remove_metadata(true)` on an upload collection removes this data before anything is stored. Payload has no such setting, so it is off by default.

Nothing is encoded again, so every pixel and every sound stays the same (`crates/files/src/metadata`).

- **Photos:** JPEG, PNG, WebP, GIF, TIFF, HEIC and AVIF. Exif with GPS data, XMP, IPTC, comments, thumbnails, and everything behind the end of the picture go away, such as the video of a motion photo. The colour profile and how the photo is turned stay. The extra brightness that some phones store for HDR screens is lost, and the resolution for printing if only Exif names it.
- **Videos:** MP4, MOV, M4V, 3GP, WebM and MKV. The place, dates, camera, titles and cover pictures go away, and in MP4 and MOV all tracks that are neither picture nor sound, because GoPros, drones and iPhones write the route into such tracks. So subtitles, chapters and timecodes in the file are lost. How the video is turned and the marks of 360° videos stay. The file keeps its size: zeros take the place of the removed data.
- **Refused with 400,** so nothing gets through unnoticed: other formats of images and videos, such as PSD, raw photos, AVI and MPEG-TS, broken files, WebM and MKV with subtitles, and live recordings in pieces (fragmented MP4) with such an extra track.
- **Not covered:** SVG, BMP and icon files, sound files, PDFs and all other files are stored unchanged, also when they hold a place. Some dash cams hide the place inside of the picture or sound data of a video. It stays there.
- **Every way of uploading** is covered: forms, two steps, URLs, the Local API and copies of older documents. Browsers do not send files of such a collection straight to the storage provider, also not in segments, because then the provider would hold the original. A reference to a file at the provider is refused with 400. With `use_temp_files` in the settings for uploads, large videos wait on the disk instead of in memory, and a cleaned copy lies next to them until the upload has ended.
- **Files from before** the setting was turned on stay as they are until someone uploads them again.
- A `beforeOperation` hook still sees the file as it was sent. Transformers and later hooks see it without metadata.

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

Browser tests: `compat/pass/browser/files.txt` lists 173 that pass. Ten do not, with the reasons in `packages/panel/excluded.toml`. Two of those compare a numeric id with a text, which fails with real Payload on Postgres too.

## Watch out

- This area owns the official `plugin-cloud-storage`, because the storage packages are built on it.
- The storage suites empty the buckets they share, so never run two of them at once.
- `graviola` signs with RSA for Google Cloud Storage. It was there before, as part of HTTPS.
- Payload 4 never resizes SVG files, so `resvg` with its abandoned font crates is not needed.
- Images are read and written by `image` (GIF, JPEG, PNG, TIFF, and reading WebP), `jpeg-encoder`, and the crates of the `heifer` project (WebP and AVIF), resized by `fast_image_resize`, and `moxcms` converts colour profiles. None of them needs C. The `gamut` crates were used before: they needed 4 times as long for WebP and 40 times as long for AVIF. `ravif` depends on the abandoned crate `paste`. `zenwebp` and `zenavif` are under the AGPL, which does not fit the MIT licence.
- `jpeg-encoder` is based in part on the work of the Independent JPEG Group. Their licence asks for this sentence in the documentation of every program that contains it.
- `heifer` is used without its features `heic` and `encoder`, because they bring a decoder and an encoder for HEVC, which is patented. Its encoders for AVIF and WebP are used directly, and `crates/images/src/avif.rs` puts the AVIF file together.
- The deflate levels of PNG are about half of what the app asks for. That gives files as large as Payload's in the same time.

### Tests that cannot pass as they are

They read what a transformer or hook noted in a JavaScript object, replace one while they run, or never call Cargohold. These Rust tests check the same in their place. A file without a folder is in `crates/files/tests`.

`upload-transformers`, in `transformers.rs`:

| Payload's test | Rust test |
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

`upload-dynamic`, in `history.rs`:

| Payload's test | Rust test |
| --- | --- |
| Sizes built from the original, the plain address and `?original=true` | `a_size_is_built_from_the_original` |
| Signing without reading the original | `a_signed_address_needs_no_file` |
| The folder in the address of a file built on request | `a_file_built_on_request_is_found_by_its_folder` in `cloud.rs` |
| Old main files, request parameters, a size that was removed | `an_old_version_is_built_with_its_own_edits` |
| Addresses of a version whose files share a name | `the_original_of_an_old_version_keeps_its_own_address` |
| Access of old versions | `an_old_version_needs_access_in_the_requested_language`, `read_access_also_counts_for_the_fields_of_an_old_version` |
| The four restores that fail or leave a size out, and the return of a size | `files_built_on_request_are_restored_if_the_config_still_builds_them`, `a_size_that_a_version_never_had_may_be_missing` |
| Restores of stored files, the name of a restored size | `a_stored_file_stays_stored_when_it_is_restored` |
| The three about the caller's context | None. Cloud storage keeps nothing in the context. |

`file-versioning`, in `history.rs`:

| Payload's test | Rust test |
| --- | --- |
| Access before a missing or damaged file is reported | `access_is_checked_before_a_missing_file_is_reported` |
| The latest draft, with and without transformers | `the_file_of_the_latest_draft_is_served` |
| A size that is no longer configured | `a_size_that_is_gone_from_the_config_stays_with_its_version` |
| Renames in a folder and without access | `a_renamed_file_in_a_folder_keeps_its_old_address_in_the_history`, `a_rename_needs_update_access` |
| Deletes with failing hooks, waiting for the operation around | `files_go_with_deleted_documents_although_a_hook_fails`, `files_are_removed_after_everything_around_the_delete_has_ended` |
| Pruned versions | `a_file_goes_with_the_last_version_that_names_it` |
| The type a rebuild is planned with, sizes for `beforeChange`, claimed keys of a copy | `edits_are_planned_and_saved_with_the_right_file` |
| A key that is not JSON | None. Values are always JSON in Rust. |

`uploads`:

| Payload's test | Rust test |
| --- | --- |
| An AVIF image becomes PNG, in the browser | `an_avif_image_becomes_png_and_its_sizes_stay_avif` in `cloud.rs` |
| Cookies, addresses without a server, the header filter | `only_the_own_server_gets_cookies`, `without_a_server_address_the_own_server_has_to_be_trusted` and `a_filter_decides_about_headers_for_each_server` in `sources.rs` |
| Private addresses | `only_public_addresses_are_safe` in `crates/files/src/address.rs` |
| A name with `#`, own files in a change of many documents, temporary files | `a_name_with_a_hash_is_encoded_in_the_address`, `every_document_of_a_change_has_its_own_file` and `a_file_on_the_disk_is_checked_like_one_in_memory` in `sources.rs` |
| The 13 about SVG and XML content | the tests in `crates/files/src/svg.rs` and `dangerous_files_are_refused` in `checks.rs` |
| The place of temporary files | `temp_files_are_removed_after_an_error` in `crates/http/src/multipart.rs` |
| Copying instead of reading, detection without `withPayload` | None. They look at calls of Node and at the build of Next.js. |

`plugin-cloud-storage` is covered by `cloud.rs` and by the tests in `crates/files/src/cloud/folder.rs`, `prefix.rs` and `names.rs`. Its seven tests of uploads through the R2 Worker have no counterpart, see R2 above.

The storage packages:

| Payload's test | Rust test |
| --- | --- |
| Upload sessions of S3 | `sessions.rs` |
| A completion of Vercel Blob in several requests | `a_file_in_segments_is_put_together_in_steps` in `crates/cloud-storage/src/vercel_blob/tests.rs` |
| Copies of S3, Google Cloud Storage and Azure | `a_copy_keeps_its_source_and_overwrites_nothing` in the tests of each provider |
| Azure reading only parts of a file | `only_the_needed_parts_of_a_film_are_read` in `cloud.rs` |
| Azure containers that are public or private | `a_container_is_created_once` in `crates/cloud-storage/src/azure/tests.rs` |
| Same names under two prefixes | `a_file_built_on_request_is_found_by_its_folder` in `cloud.rs` |
| R2 | the tests in `crates/cloud-storage/src/r2.rs`. Those about the Worker, its markers and its memory have no counterpart. |

## Read in Payload

- [`packages/payload/src/uploads`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/uploads)
- [`packages/transformer-sharp`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/transformer-sharp)
- [`packages/plugin-cloud-storage`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/plugin-cloud-storage)
- [`packages/storage-s3`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/storage-s3)
- [`packages/storage-gcs`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/storage-gcs)
- [`packages/storage-azure`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/storage-azure)
- [`packages/storage-vercel-blob`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/storage-vercel-blob)
- [`packages/storage-r2`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/storage-r2)
