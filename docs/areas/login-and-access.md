# Login and access

Signs users in with their existing passwords and decides what they may do.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/auth` |
| Starts after | [First slice](first-slice.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations) |
| Needed by | [Panel, server side](panel-server.md) |

## State

- **There:** creating users, the first user, login with email or username, logout, refresh, sessions, refresh tokens, locked accounts, the current user, reading the user from a token, a cookie, an API key or an own strategy, forgot and reset password, unlock, verify by email, showing an API key, moving API keys to a new secret, base access, permissions, and encryption that reads Payload's values in both directions.
- **Payload's integration tests:** 265 of 313 pass and are in `compat/pass/login-and-access.txt`. The other 48 cannot run through the stand-in, and that file gives the reason for each.
- **Payload's browser tests:** 130 of 135 pass with `bun packages/panel/e2e.ts --server cargohold auth auth-api-key auth-basic auth-session access-control`. The other five cannot pass, see [below](#browser-tests-that-cannot-pass).
- **Tokens and sessions** of Payload work in Cargohold and the other way round. `bun compat/run.ts mixed auth` lets both take turns on one database.
- Hashing runs 600,000 rounds on a thread of its own. `Cargo.toml` turns optimization on for these crates in debug builds, or a login would take seconds.

What other areas call:

| Function | Use |
| --- | --- |
| `endpoints(&auth)`, `root_endpoints()` | The routes for login, for each collection with login and for the app |
| `fields(&auth, &own)`, `before_read(&auth)` | The login fields of a collection, without those it defines itself, and the hook that hides its API key |
| `collection_access(slug, access)`, `global_access(slug, access)` | The access rules after base access and the defaults |
| `read_collection_versions`, `read_global_versions` | Access to versions. `read_versions` stays `None` when the app sets no rule, and then these use the rule for reading |
| `read_collection_version(collection, args, parent)` | The same for one version. `args.id` is the ID of the version, and the rule for reading gets the ID of its document |
| `can_access_admin(&req)` | Whether the user may open the panel |
| `register`, `ensure_username_or_email`, `change_password`, `send_verification_email` | Creating and updating users |
| `without_cross_site_user(&req)` | For `GET` routes that change something. Drops the user when another site opened the address |
| `Keyring::of(&config)`, `rotate_secret(&cms, args)` | Encryption with the app's secret |

What differs from Payload:

- Only tokens signed with HS256 are accepted, the only kind that Payload creates.
- A login, logout or refresh writes only the sessions of the user, and a password reset only the fields it changes. Payload writes the whole user back, which can undo a change made at the same time.
- Forgot password with only a username, in a collection without usernames, answers "Missing email." Payload drops the filter and mails any one user.
- The first user's login cookie holds the token when `removeTokenFromResponses` is set. Payload sends an empty cookie.
- The user in the answer to a login or a password reset has the stored values. Payload changes groups that hold fields with `saveToJWT` while it writes the token: it adds the claim names and shows default values in place of the stored ones.
- A new password that is not text is refused with "This field is required." Payload fails with status 500, or counts the entries of a list.
- A rule with several conditions in one object is ported with `.and()`, so a permission result shows them as an `and` list. The meaning is the same.

### Tests that cannot pass as they are

They replace a hook, the clock, the email or the database in JavaScript while they run, or never reach the server. These Rust tests in `crates/auth` check the same in their place.

| Payload's test | Rust test |
| --- | --- |
| `auth`, should not lose data if login throws | `a_failing_hook_ends_the_new_session` |
| `auth`, should preserve a password changed during login | `a_password_changed_during_login_stays` |
| `auth`, should serialize concurrent reset email requests, minimum request interval | `simultaneous_requests_send_one_email`, `forgotten_passwords_are_reset_by_email` |
| `auth`, should release the request interval after an email error | `a_failed_email_can_be_repeated_at_once` |
| `auth` and `access-control`, reset password with an expired token | `expired_reset_tokens_are_refused` |
| `auth`, the two refresh token tests that move the clock | `a_refresh_token_outlives_the_token`, `a_used_refresh_token_ends_the_session` |
| `auth`, should return a user with read access from the refresh operation | `a_refresh_returns_only_readable_fields` |
| `auth`, should run afterRead hooks and populate req.user at the configured auth depth | `the_user_of_a_request_is_read_like_a_document` |
| `auth`, should restrict API key management to accepted admin users by default | `only_admins_change_keys` |
| `auth`, the four about the encryption envelope, and `reencrypt` | `values_encrypted_by_payload_are_read`, `changed_values_are_rejected`, `secrets_can_be_changed`, `keys_move_to_a_new_secret` |
| `auth`, email format validation | The write path, `crates/fields/tests/validate.rs` |
| `auth`, fields saved to JWT | `claims_follow_save_to_jwt` |
| `auth`, framework server login result | None. There is no login function for a framework server in Rust. |
| `auth`, should handle constrained dotted data | None. It checks the prototypes of JavaScript objects. |
| `access-control`, the four that count database queries | `equal_queries_run_once` |
| `access-control`, `beforeDelete` hooks within delete access | The write path, `crates/ops-write/tests/delete.rs` |
| `access-control`, the five for `findVersionByID` | Versions and globals |
| `base-access`, base admin access in access results | `base_access_closes_the_panel` |

### Browser tests that cannot pass

| Payload's test | Reason |
| --- | --- |
| `auth`, server functions: log in, refresh and log out | The buttons of the test app call its own JavaScript functions on the server. An app ports them to endpoints, or calls the REST API. |
| `auth-api-key`, should regenerate and revoke an API key | At this commit it cannot pass with Payload either. It asks `/api/api-keys/me` for a user that the default access rule hides, and Payload answers 403 like Cargohold. `updates_keep_or_remove_the_key` checks the keys. |
| `auth-api-key`, should report an API key update request failure | It clicks `#confirm-action`, and nothing in Payload has this ID at this commit. |

## Work, in this order

1. Password check and hashing that accept Payload's stored values.
2. Tokens, cookies and sessions signed with `PAYLOAD_SECRET`, usable by both systems.
3. Login, logout, refresh, me, forgot and reset password, verify email, lockout, first user.
4. API keys and login with a username.
5. Custom login strategies written in Rust.
6. Access rules for collections, globals and fields, and the permission result the panel reads.

## Done when

- A token made by Payload works in Cargohold, and the other way round.
- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `auth` | 152 | 16 |
| `auth-api-key` | 11 | 9 |
| `auth-basic` | 0 | 2 |
| `auth-session` | 0 | 6 |
| `access-control` | 129 | 102 |
| `base-access` | 7 | 0 |
| `login-with-username` | 4 | 0 |

## Watch out

- Compare secrets in constant time.
- Use the RustCrypto crates. No crate that builds C.

## Read in Payload

- [`packages/payload/src/auth`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/auth)
- [`packages/payload/src/utilities/canAccessAdmin.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/utilities/canAccessAdmin.ts)
