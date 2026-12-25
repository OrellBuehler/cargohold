use cargohold::{
    AfterLogoutArgs, AuthStrategyArgs, AuthStrategyResult, Endpoint, Error, MeHookArgs, MeResult,
    RefreshHookArgs, RefreshResult, Req, Response, Result,
};

// Not ported yet: auth-session/testOAuthProvider.ts:146
//
// async ({
//   canSetHeaders,
//   headers,
//   payload,
// }) => {
//   const { accessToken, refreshToken } = readOAuthCookies(headers)
//   let lookup = testOAuthSessionStore.readAccessToken({ token: accessToken })
//   let responseHeaders: Headers | undefined
//
//   if (lookup.status === AUTH_SESSION_TEST_STATUS.UNAUTHENTICATED && canSetHeaders) {
//     lookup = testOAuthSessionStore.rotate({ refreshToken })
//
//     if (lookup.status === AUTH_SESSION_TEST_STATUS.AUTHENTICATED) {
//       refreshedSessionsByRequestHeaders.set(headers, lookup.session)
//       responseHeaders = new Headers()
//       appendOAuthSessionCookies({ headers: responseHeaders, session: lookup.session })
//     }
//   }
//
//   if (lookup.status === AUTH_SESSION_TEST_STATUS.UNAUTHENTICATED) {
//     return { user: null }
//   }
//
//   const user = await payload.findByID({
//     id: lookup.session.userID,
//     collection: authSessionUsersSlug,
//     overrideAccess: true,
//   })
//
//   return {
//     responseHeaders,
//     user: {
//       ...user,
//       _strategy: authSessionStrategyID,
//       collection: authSessionUsersSlug,
//     },
//   }
// }
pub fn authenticate_test_o_auth_session(_: AuthStrategyArgs) -> Result<AuthStrategyResult> {
    Err(Error::not_implemented(
        "auth-session/testOAuthProvider.ts:146",
    ))
}

// Not ported yet: auth-session/testOAuthProvider.ts:185
//
// ({ args, user }) => {
//   const refreshedSession = refreshedSessionsByRequestHeaders.get(args.req.headers)
//
//   if (refreshedSession) {
//     return {
//       exp: Math.floor(refreshedSession.accessTokenExpiresAtMs / 1000),
//       user,
//     }
//   }
//
//   const { accessToken } = readOAuthCookies(args.req.headers)
//   const lookup = testOAuthSessionStore.readAccessToken({ token: accessToken })
//
//   if (lookup.status === AUTH_SESSION_TEST_STATUS.UNAUTHENTICATED) {
//     return
//   }
//
//   return {
//     exp: Math.floor(lookup.session.accessTokenExpiresAtMs / 1000),
//     user,
//   }
// }
pub fn expose_test_o_auth_session_expiration(_: MeHookArgs) -> Result<Option<MeResult>> {
    Err(Error::not_implemented(
        "auth-session/testOAuthProvider.ts:185",
    ))
}

// Not ported yet: auth-session/testOAuthProvider.ts:208
//
// async ({ args, user }) => {
//   const sessionRefreshedDuringAuthentication = refreshedSessionsByRequestHeaders.get(
//     args.req.headers,
//   )
//   let session = sessionRefreshedDuringAuthentication
//
//   refreshedSessionsByRequestHeaders.delete(args.req.headers)
//
//   if (!session) {
//     const { refreshToken } = readOAuthCookies(args.req.headers)
//     const lookup = testOAuthSessionStore.rotate({ refreshToken })
//
//     if (lookup.status === AUTH_SESSION_TEST_STATUS.UNAUTHENTICATED) {
//       throw new Forbidden(args.req.t)
//     }
//
//     session = lookup.session
//   }
//
//   await providerRefreshBarrier.wait({
//     phase: AUTH_SESSION_REFRESH_BARRIER_PHASES.AFTER_ROTATION,
//   })
//
//   args.req.responseHeaders ??= new Headers()
//
//   if (!sessionRefreshedDuringAuthentication) {
//     appendOAuthSessionCookies({ headers: args.req.responseHeaders, session })
//   }
//
//   return {
//     exp: Math.floor(session.accessTokenExpiresAtMs / 1000),
//     refreshedToken: session.accessToken,
//     user,
//   }
// }
pub fn rotate_test_o_auth_session(_: RefreshHookArgs) -> Result<Option<RefreshResult>> {
    Err(Error::not_implemented(
        "auth-session/testOAuthProvider.ts:208",
    ))
}

// Not ported yet: auth-session/testOAuthProvider.ts:244
//
// ({ req }) => {
//   const cookies = readOAuthCookies(req.headers)
//
//   refreshedSessionsByRequestHeaders.delete(req.headers)
//   testOAuthSessionStore.revoke(cookies)
//   req.responseHeaders ??= new Headers()
//   appendExpiredOAuthCookies(req.responseHeaders)
// }
pub fn revoke_test_o_auth_session_after_logout(_: AfterLogoutArgs) -> Result<()> {
    Err(Error::not_implemented(
        "auth-session/testOAuthProvider.ts:244",
    ))
}

pub fn reset_test_o_auth_session() -> Endpoint {
    Endpoint::post("/test-auth/reset", reset_test_o_auth_session_handler)
}

// Not ported yet: auth-session/testOAuthProvider.ts:254
//
// async (req) => {
//   const nowMs = await readNonNegativeTimeValue({ key: 'nowMs', req })
//
//   if (nowMs === undefined) {
//     return Response.json(
//       { message: 'nowMs must be a non-negative finite number.' },
//       { status: 400 },
//     )
//   }
//
//   providerRefreshBarrier.reset()
//
//   return Response.json({ nowMs: testOAuthSessionStore.reset({ nextNowMs: nowMs }) })
// }
fn reset_test_o_auth_session_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented(
        "auth-session/testOAuthProvider.ts:254",
    ))
}

pub fn login_test_o_auth_session() -> Endpoint {
    Endpoint::post("/test-auth/login", login_test_o_auth_session_handler)
}

// Not ported yet: auth-session/testOAuthProvider.ts:273
//
// async (req) => {
//   const result = await req.payload.find({
//     collection: authSessionUsersSlug,
//     limit: 1,
//     overrideAccess: true,
//   })
//   const user = result.docs[0]
//
//   if (!user) {
//     return Response.json({ message: 'The session test user was not found.' }, { status: 404 })
//   }
//
//   const session = testOAuthSessionStore.create({ userID: user.id })
//   const headers = new Headers()
//
//   appendOAuthSessionCookies({ headers, session })
//
//   return Response.json(
//     {
//       expiresAtMs: session.accessTokenExpiresAtMs,
//     },
//     { headers },
//   )
// }
fn login_test_o_auth_session_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented(
        "auth-session/testOAuthProvider.ts:273",
    ))
}

pub fn advance_test_o_auth_session_clock() -> Endpoint {
    Endpoint::post(
        "/test-auth/clock/advance",
        advance_test_o_auth_session_clock_handler,
    )
}

// Not ported yet: auth-session/testOAuthProvider.ts:302
//
// async (req) => {
//   const durationMs = await readNonNegativeTimeValue({ key: 'durationMs', req })
//
//   if (durationMs === undefined) {
//     return Response.json(
//       { message: 'durationMs must be a non-negative finite number.' },
//       { status: 400 },
//     )
//   }
//
//   return Response.json({ nowMs: testOAuthSessionStore.advanceBy({ durationMs }) })
// }
fn advance_test_o_auth_session_clock_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented(
        "auth-session/testOAuthProvider.ts:302",
    ))
}

pub fn revoke_test_o_auth_session() -> Endpoint {
    Endpoint::post("/test-auth/revoke", revoke_test_o_auth_session_handler)
}

// Not ported yet: auth-session/testOAuthProvider.ts:319
//
// (req) => {
//   const isRevoked = testOAuthSessionStore.revoke(readOAuthCookies(req.headers))
//
//   return Response.json({ isRevoked })
// }
fn revoke_test_o_auth_session_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented(
        "auth-session/testOAuthProvider.ts:319",
    ))
}

pub fn arm_provider_refresh_barrier() -> Endpoint {
    Endpoint::post(
        "/test-auth/refresh-barrier/arm",
        arm_provider_refresh_barrier_handler,
    )
}

// Not ported yet: auth-session/testOAuthProvider.ts:329
//
// async (req) => {
//   const body: unknown = req.json ? await req.json() : req.body
//
//   if (
//     !body ||
//     typeof body !== 'object' ||
//     !('phase' in body) ||
//     !isRefreshBarrierPhase(body.phase)
//   ) {
//     return Response.json(
//       { message: 'A valid refresh barrier phase is required.' },
//       { status: 400 },
//     )
//   }
//
//   providerRefreshBarrier.arm({ phase: body.phase })
//
//   return Response.json({ phase: body.phase })
// }
fn arm_provider_refresh_barrier_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented(
        "auth-session/testOAuthProvider.ts:329",
    ))
}

pub fn read_provider_refresh_barrier() -> Endpoint {
    Endpoint::get(
        "/test-auth/refresh-barrier/status",
        read_provider_refresh_barrier_handler,
    )
}

// Not ported yet: auth-session/testOAuthProvider.ts:353
//
// () => Response.json(providerRefreshBarrier.read() ?? null)
fn read_provider_refresh_barrier_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented(
        "auth-session/testOAuthProvider.ts:353",
    ))
}

pub fn release_provider_refresh_barrier() -> Endpoint {
    Endpoint::post(
        "/test-auth/refresh-barrier/release",
        release_provider_refresh_barrier_handler,
    )
}

// Not ported yet: auth-session/testOAuthProvider.ts:359
//
// () => {
//   providerRefreshBarrier.release()
//
//   return Response.json({ isReleased: true })
// }
fn release_provider_refresh_barrier_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented(
        "auth-session/testOAuthProvider.ts:359",
    ))
}
