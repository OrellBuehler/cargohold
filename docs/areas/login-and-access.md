# Login and access

Signs users in with their existing passwords and decides what they may do.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/auth` |
| Starts after | [First slice](first-slice.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations) |
| Needed by | [Panel, server side](panel-server.md) |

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
