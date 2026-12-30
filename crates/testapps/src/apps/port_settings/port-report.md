# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 5 |
| Globals | 1 |
| Blocks | 0 |
| Fields | 10 |
| Endpoints | 0 |
| Functions | 1 of 1 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 1 of 1 |

## Left to do

- 1 times: was decided by an environment variable while porting

### environment

- `process.env.STRICT` was decided by an environment variable while porting, `src/environment.ts:23`

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@payloadcms/db-postgres` | done, the config uses `cargohold::postgres` | `src/payload.config.ts` |
| `@payloadcms/db-sqlite` | done, the config uses `cargohold::sqlite` | `src/payload.config.ts` |
| `@payloadcms/email-nodemailer` | done, the config uses `cargohold::smtp_email` | `src/payload.config.ts` |
| `@payloadcms/email-resend` | done, the config uses `cargohold::resend_email` | `src/payload.config.ts` |
| `@payloadcms/kv-redis` | done, the config uses `cargohold::redis_kv` | `src/payload.config.ts` |
| `@payloadcms/storage-s3` | done, the config uses `cargohold::storage` | `src/payload.config.ts` |
| `node:path` | the most used functions are in `cargohold::js`, others are listed as left to do | `src/payload.config.ts` |
| `node:url` | part of Node, use Rust's standard library | `src/payload.config.ts` |

## Types for the website

`cargohold generate:types` writes `payload-types.ts` into the folder of the Rust app. The website reads `src/payload-types.ts` in its own folder. To write there, set `TypescriptConfig::output_file` to the path of that file, such as `../settings/src/payload-types.ts`.

## Environment variables

The Rust code reads the same variables as the app:

- `API_KEYS`
- `AUTO_LOGIN`
- `CONNECTIONS`
- `COOKIE_DOMAIN`
- `COOKIE_PREFIX`
- `DATABASE_FILE`
- `DATABASE_URL`
- `DEFAULT_TITLE`
- `DEPTH`
- `DRAFTS`
- `FRONTEND_URL`
- `LOCK_MINUTES`
- `MAIL_FROM`
- `MAIL_KEY`
- `NODE_ENV`
- `ORIGINS`
- `PAYLOAD_SECRET`
- `PREVIEW_SECRET`
- `REDIS_URL`
- `RESEND_API_KEY`
- `S3_ACCESS_KEY_ID`
- `S3_BUCKET`
- `S3_ENDPOINT`
- `S3_FORCE_PATH_STYLE`
- `S3_PREFIX`
- `S3_REGION`
- `S3_SECRET_ACCESS_KEY`
- `SERVER_URL`
- `SESSION`
- `SHOP_NAME`
- `SHOP_URL`
- `SMTP_HOST`
- `SMTP_PASSWORD`
- `SMTP_PORT`
- `SMTP_SECURE`
- `SMTP_USER`
- `STRICT`
- `SUPPORT_EMAIL`
- `UPLOAD_MB`
- `WITH_NOTES`
- `WITH_PRICES`
- `WITH_REPORTS`

Without `NODE_ENV`, a release build is in `production` and a debug build in `development`, like `next start` and `next dev`.
