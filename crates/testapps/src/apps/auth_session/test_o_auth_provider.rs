use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use cargohold::{
    AfterLogoutArgs, AuthStrategyArgs, AuthStrategyResult, DocumentExt, Endpoint, Error, Find,
    FindById, Id, LocalApi, MeHookArgs, MeResult, RefreshHookArgs, RefreshResult, Req, Response,
    Result, User, Value, json, json_response, read_data,
};
use http::{
    HeaderMap, HeaderValue, StatusCode,
    header::{COOKIE, SET_COOKIE},
};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

const ACCESS_COOKIE: &str = "auth-session-access-token";

const ACCESS_LIFETIME: i64 = 300_000;

const AFTER_ROTATION: &str = "after-rotation";

const REFRESH_COOKIE: &str = "auth-session-refresh-token";

const REFRESH_LIFETIME: i64 = 1_800_000;

const RENEWED: &str = "renewedTestOAuthSession";

const USERS: &str = "auth-session-users";

static PROVIDER: LazyLock<Mutex<Provider>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Provider {
    barrier: Option<watch::Sender<Barrier>>,
    clock: Option<i64>,
    created: u64,
    sessions: HashMap<u64, Session>,
    tokens: HashMap<String, u64>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Barrier {
    entered_count: usize,
    is_released: bool,
    phase: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Session {
    access_token: String,
    access_expires: i64,
    refresh_token: String,
    refresh_expires: i64,
    user: Id,
}

fn provider() -> MutexGuard<'static, Provider> {
    PROVIDER.lock().unwrap_or_else(PoisonError::into_inner)
}

fn real_time() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH);
    elapsed.unwrap_or_default().as_millis() as i64
}

impl Provider {
    fn now(&self) -> i64 {
        self.clock.unwrap_or_else(real_time)
    }

    fn create(&mut self, user: Id) -> Session {
        self.store(self.created, user)
    }

    fn store(&mut self, id: u64, user: Id) -> Session {
        self.created += 1;
        let session = Session {
            access_token: format!("access-{}", self.created),
            access_expires: self.now() + ACCESS_LIFETIME,
            refresh_token: format!("refresh-{}", self.created),
            refresh_expires: self.now() + REFRESH_LIFETIME,
            user,
        };
        self.tokens.insert(session.access_token.clone(), id);
        self.tokens.insert(session.refresh_token.clone(), id);
        self.sessions.insert(id, session.clone());
        session
    }

    fn by_access_token(&self, headers: &HeaderMap) -> Option<Session> {
        let token = cookie(headers, ACCESS_COOKIE)?;
        let session = self.sessions.get(self.tokens.get(token)?)?;
        let is_valid = session.access_token == token && session.access_expires > self.now();
        is_valid.then(|| session.clone())
    }

    fn rotate(&mut self, headers: &HeaderMap) -> Option<Session> {
        let token = cookie(headers, REFRESH_COOKIE)?;
        let id = *self.tokens.get(token)?;
        let session = self.sessions.get(&id)?;
        if session.refresh_token != token || session.refresh_expires <= self.now() {
            return None;
        }
        let user = session.user.clone();
        Some(self.store(id, user))
    }

    fn revoke(&mut self, headers: &HeaderMap) -> bool {
        [ACCESS_COOKIE, REFRESH_COOKIE]
            .into_iter()
            .find_map(|name| self.tokens.get(cookie(headers, name)?).copied())
            .is_some_and(|id| self.sessions.remove(&id).is_some())
    }

    fn release(&self) {
        if let Some(barrier) = &self.barrier {
            barrier.send_modify(|barrier| barrier.is_released = true);
        }
    }

    fn enter(&self, phase: &str) -> Option<watch::Receiver<Barrier>> {
        let barrier = self.barrier.as_ref()?;
        let is_closed = barrier.send_if_modified(|barrier| {
            let is_closed = barrier.phase == phase && !barrier.is_released;
            barrier.entered_count += usize::from(is_closed);
            is_closed
        });
        is_closed.then(|| barrier.subscribe())
    }
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let cookies = headers.get(COOKIE)?.to_str().ok()?.split(';');
    let mut cookies = cookies.filter_map(|cookie| cookie.trim().split_once('='));
    cookies.find_map(|(key, value)| (key == name && !value.is_empty()).then_some(value))
}

fn add_cookie(headers: &mut HeaderMap, name: &str, token: &str, expires: i64) -> Result<()> {
    let seconds = (expires - real_time()) / 1000;
    let cookie = format!("{name}={token}; Max-Age={seconds}; Path=/; HttpOnly=true; SameSite=Lax");
    headers.append(SET_COOKIE, HeaderValue::try_from(cookie)?);
    Ok(())
}

fn session_cookies(session: &Session) -> Result<HeaderMap> {
    let mut headers = HeaderMap::new();
    let Session {
        access_token,
        access_expires,
        refresh_token,
        refresh_expires,
        ..
    } = session;
    add_cookie(&mut headers, ACCESS_COOKIE, access_token, *access_expires)?;
    add_cookie(
        &mut headers,
        REFRESH_COOKIE,
        refresh_token,
        *refresh_expires,
    )?;
    Ok(headers)
}

fn respond_with(req: &Req, cookies: HeaderMap) {
    req.response_headers.update(|headers| {
        for cookie in cookies.get_all(SET_COOKIE) {
            headers.append(SET_COOKIE, cookie.clone());
        }
    });
}

pub async fn authenticate_test_o_auth_session(
    args: AuthStrategyArgs,
) -> Result<AuthStrategyResult> {
    let mut response_headers = None;
    let mut session = provider().by_access_token(&args.headers);
    if session.is_none() && args.can_set_headers {
        session = provider().rotate(&args.headers);
        if let Some(session) = &session {
            args.req
                .context
                .set(RENEWED, serde_json::to_value(session)?);
            response_headers = Some(session_cookies(session)?);
        }
    }
    let Some(session) = session else {
        return Ok(AuthStrategyResult::default());
    };
    let find = FindById::new(USERS, session.user).override_access(true);
    let mut user = args.req.cms.find_by_id(find).await?.unwrap_or_default();
    let strategy = format!("{USERS}-{}", args.strategy_name);
    user.insert("_strategy".into(), strategy.into());
    Ok(AuthStrategyResult {
        user: Some(User::new(USERS, user)),
        response_headers,
    })
}

pub fn expose_test_o_auth_session_expiration(args: MeHookArgs) -> Result<Option<MeResult>> {
    let session = match args.req.context.get(RENEWED) {
        Some(session) => Some(serde_json::from_value(session)?),
        None => provider().by_access_token(&args.req.headers),
    };
    Ok(session.map(|session: Session| MeResult {
        exp: Some(session.access_expires / 1000),
        user: Some(args.user.into()),
        ..MeResult::default()
    }))
}

pub async fn rotate_test_o_auth_session(args: RefreshHookArgs) -> Result<Option<RefreshResult>> {
    let req = args.req;
    let renewed = req.context.remove(RENEWED);
    let is_renewed = renewed.is_some();
    let session: Session = match renewed {
        Some(session) => serde_json::from_value(session)?,
        None => {
            let session = provider().rotate(&req.headers);
            session.ok_or_else(|| Error::forbidden(&req.i18n))?
        }
    };
    let barrier = provider().enter(AFTER_ROTATION);
    if let Some(mut barrier) = barrier {
        let _ = barrier.wait_for(|barrier| barrier.is_released).await;
    }
    if !is_renewed {
        respond_with(&req, session_cookies(&session)?);
    }
    Ok(Some(RefreshResult {
        exp: session.access_expires / 1000,
        refreshed_token: session.access_token,
        user: args.user.into(),
        ..RefreshResult::default()
    }))
}

pub fn revoke_test_o_auth_session_after_logout(args: AfterLogoutArgs) -> Result<()> {
    let req = args.req;
    req.context.remove(RENEWED);
    provider().revoke(&req.headers);
    let mut cookies = HeaderMap::new();
    for name in [ACCESS_COOKIE, REFRESH_COOKIE] {
        add_cookie(&mut cookies, name, "", 0)?;
    }
    respond_with(&req, cookies);
    Ok(())
}

pub fn reset_test_o_auth_session() -> Endpoint {
    Endpoint::post("/test-auth/reset", reset_test_o_auth_session_handler)
}

async fn time_value(req: &Req, name: &str) -> Option<i64> {
    let req = read_data(req).await.ok()?;
    let value = req.data.as_ref()?.get(name)?.as_i64();
    value.filter(|value| *value >= 0)
}

fn refuse(message: &str) -> Result<Response> {
    json_response(StatusCode::BAD_REQUEST, &json!({ "message": message }))
}

async fn reset_test_o_auth_session_handler(req: Req) -> Result<Response> {
    let Some(now) = time_value(&req, "nowMs").await else {
        return refuse("nowMs must be a non-negative finite number.");
    };
    let mut provider = provider();
    provider.release();
    *provider = Provider {
        clock: Some(now),
        created: provider.created,
        ..Provider::default()
    };
    json_response(StatusCode::OK, &json!({ "nowMs": now }))
}

pub fn login_test_o_auth_session() -> Endpoint {
    Endpoint::post("/test-auth/login", login_test_o_auth_session_handler)
}

async fn login_test_o_auth_session_handler(req: Req) -> Result<Response> {
    let find = Find::new(USERS).limit(1).override_access(true);
    let users = req.cms.find(find).await?;
    let Some(user) = users.docs.first().and_then(DocumentExt::id) else {
        let body = json!({ "message": "The session test user was not found." });
        return json_response(StatusCode::NOT_FOUND, &body);
    };
    let session = provider().create(user);
    let body = json!({ "expiresAtMs": session.access_expires });
    let mut response = json_response(StatusCode::OK, &body)?;
    response.headers_mut().extend(session_cookies(&session)?);
    Ok(response)
}

pub fn advance_test_o_auth_session_clock() -> Endpoint {
    Endpoint::post(
        "/test-auth/clock/advance",
        advance_test_o_auth_session_clock_handler,
    )
}

async fn advance_test_o_auth_session_clock_handler(req: Req) -> Result<Response> {
    let Some(duration) = time_value(&req, "durationMs").await else {
        return refuse("durationMs must be a non-negative finite number.");
    };
    let mut provider = provider();
    let now = provider.now() + duration;
    provider.clock = Some(now);
    json_response(StatusCode::OK, &json!({ "nowMs": now }))
}

pub fn revoke_test_o_auth_session() -> Endpoint {
    Endpoint::post("/test-auth/revoke", revoke_test_o_auth_session_handler)
}

fn revoke_test_o_auth_session_handler(req: Req) -> Result<Response> {
    let is_revoked = provider().revoke(&req.headers);
    json_response(StatusCode::OK, &json!({ "isRevoked": is_revoked }))
}

pub fn arm_provider_refresh_barrier() -> Endpoint {
    Endpoint::post(
        "/test-auth/refresh-barrier/arm",
        arm_provider_refresh_barrier_handler,
    )
}

async fn arm_provider_refresh_barrier_handler(req: Req) -> Result<Response> {
    let req = read_data(&req).await?;
    let phase = req.data.as_ref().and_then(|data| data.get("phase"));
    if phase != Some(&Value::from(AFTER_ROTATION)) {
        return refuse("A valid refresh barrier phase is required.");
    }
    let mut provider = provider();
    provider.release();
    provider.barrier = Some(watch::Sender::new(Barrier {
        phase: AFTER_ROTATION.into(),
        ..Barrier::default()
    }));
    json_response(StatusCode::OK, &json!({ "phase": AFTER_ROTATION }))
}

pub fn read_provider_refresh_barrier() -> Endpoint {
    Endpoint::get(
        "/test-auth/refresh-barrier/status",
        read_provider_refresh_barrier_handler,
    )
}

fn read_provider_refresh_barrier_handler(_: Req) -> Result<Response> {
    let provider = provider();
    let barrier = provider.barrier.as_ref();
    let barrier = barrier.map(|barrier| barrier.borrow().clone());
    json_response(StatusCode::OK, &barrier)
}

pub fn release_provider_refresh_barrier() -> Endpoint {
    Endpoint::post(
        "/test-auth/refresh-barrier/release",
        release_provider_refresh_barrier_handler,
    )
}

fn release_provider_refresh_barrier_handler(_: Req) -> Result<Response> {
    provider().release();
    json_response(StatusCode::OK, &json!({ "isReleased": true }))
}
