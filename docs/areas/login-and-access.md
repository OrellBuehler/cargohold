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

- **There:** creating users, the first user, login with email or username, logout, refresh, sessions, refresh tokens, locked accounts, reading the user from a token, a cookie, an API key or an own strategy, and encryption that reads Payload's values in both directions.
- **Missing:** the login fields and API key fields as Payload builds them, forgot and reset password, unlock, verify by email, showing an API key, base access and permissions. They answer 501.
- `cargohold_auth::endpoints` has the login routes. [App definition](app-definition.md) adds them to each collection with login.
- Hashing runs 600,000 rounds on a thread of its own. `Cargo.toml` turns optimization on for these crates in debug builds, or a login would take seconds.

What differs from Payload:

- Only tokens signed with HS256 are accepted, the only kind that Payload creates.
- A login, logout or refresh writes only the sessions of the user. Payload writes the whole user back, which can undo a change made at the same time.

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
