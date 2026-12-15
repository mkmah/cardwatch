//! The always-on process: JSON API and embedded web app on 127.0.0.1, plus the daily schedule.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, Query, Request, State};
use axum::http::{Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{Local, NaiveDate, NaiveTime, TimeZone};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::app::{self, Ctx, SyncOutcome};
use crate::gmail::{GmailError, Mailbox};
use crate::model::TxnKind;
use crate::notify::Notifier;
use crate::pending;
use crate::store::Store;
use crate::views::{self, TxnFilter};

pub type Connect = Arc<dyn Fn() -> Result<Box<dyn Mailbox>, GmailError> + Send + Sync>;
pub type MakeNotifier = Arc<dyn Fn() -> Box<dyn Notifier> + Send + Sync>;

pub struct AppState {
    pub ctx: Ctx,
    pub port: u16,
    pub store: Mutex<Store>,
    pub today: fn() -> NaiveDate,
    pub connect: Connect,
    pub notifier: MakeNotifier,
    /// One sync at a time, whether from the scheduler or `POST /api/sync`.
    pub sync_lock: tokio::sync::Mutex<()>,
}

pub struct ApiError(StatusCode, &'static str, String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": { "code": self.1, "message": self.2 } }))).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "internal", format!("{e:#}"))
    }
}

fn bad_request(message: impl Into<String>) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "bad_request", message.into())
}

fn not_found(message: impl Into<String>) -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "not_found", message.into())
}

type ApiResult = Result<Json<Value>, ApiError>;
type Params = Query<HashMap<String, String>>;

fn ok(v: impl serde::Serialize) -> ApiResult {
    Ok(Json(serde_json::to_value(v).map_err(anyhow::Error::from)?))
}

/// `YYYY-MM-DD`, or `YYYY-MM` meaning the month's first day for `from` and last day for `to`.
fn date_param(q: &HashMap<String, String>, key: &str) -> Result<Option<NaiveDate>, ApiError> {
    let Some(v) = q.get(key).filter(|v| !v.is_empty()) else { return Ok(None) };
    if let Ok(d) = NaiveDate::parse_from_str(v, "%Y-%m-%d") {
        return Ok(Some(d));
    }
    let first = NaiveDate::parse_from_str(&format!("{v}-01"), "%Y-%m-%d")
        .map_err(|_| bad_request(format!("{key} must be YYYY-MM-DD or YYYY-MM")))?;
    Ok(Some(if key == "to" { first + chrono::Months::new(1) - chrono::Duration::days(1) } else { first }))
}

fn month_param<'a>(q: &'a HashMap<String, String>, key: &str) -> Result<Option<&'a str>, ApiError> {
    match q.get(key).filter(|v| !v.is_empty()) {
        Some(v) if NaiveDate::parse_from_str(&format!("{v}-01"), "%Y-%m-%d").is_ok() => Ok(Some(v.as_str())),
        Some(_) => Err(bad_request(format!("{key} must be YYYY-MM"))),
        None => Ok(None),
    }
}

fn number_param(q: &HashMap<String, String>, key: &str, default: usize, max: usize) -> Result<usize, ApiError> {
    match q.get(key).filter(|v| !v.is_empty()) {
        Some(v) => v
            .parse::<usize>()
            .ok()
            .filter(|n| *n >= 1)
            .map(|n| n.min(max))
            .ok_or_else(|| bad_request(format!("{key} must be a positive integer"))),
        None => Ok(default),
    }
}

/// Blocks DNS rebinding (Host must be this machine) and cross-site writes (custom header).
async fn guard(State(state): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    let port = state.port.to_string();
    let allowed = ["127.0.0.1", "localhost"].iter().any(|h| host == *h || host == format!("{h}:{port}"));
    if !allowed {
        return ApiError(StatusCode::FORBIDDEN, "bad_host", "Host must be 127.0.0.1 or localhost".into())
            .into_response();
    }
    let reads = [Method::GET, Method::HEAD, Method::OPTIONS];
    if !reads.contains(req.method()) && req.headers().get("x-cardwatch").and_then(|v| v.to_str().ok()) != Some("1") {
        return ApiError(StatusCode::FORBIDDEN, "missing_header", "mutating requests need X-Cardwatch: 1".into())
            .into_response();
    }
    next.run(req).await
}

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/overview", get(overview))
        .route("/api/cards", get(cards))
        .route("/api/statements", get(statements))
        .route("/api/statements/{id}", get(statement))
        .route("/api/statements/{id}/paid", post(mark_paid))
        .route("/api/spend/monthly", get(spend_monthly))
        .route("/api/spend/categories", get(spend_categories))
        .route("/api/merchants/top", get(merchants_top))
        .route("/api/merchants/{merchant}/category", put(set_category))
        .route("/api/recurring", get(recurring))
        .route("/api/forecast", get(forecast))
        .route("/api/charges", get(charges))
        .route("/api/rewards/monthly", get(rewards_monthly))
        .route("/api/txns", get(txns))
        .route("/api/pending", get(pending_txns))
        .route("/api/sync", post(sync_now))
        .route("/api/{*rest}", get(api_not_found).post(api_not_found).put(api_not_found))
        .fallback(get(web))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

async fn api_not_found() -> ApiError {
    not_found("no such route")
}

fn with_store<T>(state: &AppState, f: impl FnOnce(&mut Store) -> anyhow::Result<T>) -> Result<T, ApiError> {
    let mut store = state.store.lock().map_err(|_| anyhow::anyhow!("store lock poisoned"))?;
    Ok(f(&mut store)?)
}

async fn health(State(s): State<Arc<AppState>>) -> ApiResult {
    let (count, gmail) = with_store(&s, |st| Ok((st.statement_count()?, app::gmail_state(st))))?;
    ok(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION"), "db_statements": count, "gmail_ok": gmail.gmail_ok }))
}

async fn overview(State(s): State<Arc<AppState>>) -> ApiResult {
    let today = (s.today)();
    let o = with_store(&s, |st| {
        let (statements, txns, alerts) = (st.statements()?, st.all_txns()?, st.alerts()?);
        let r = pending::reconcile(&alerts, &statements, &txns, &s.ctx.registry);
        Ok(views::overview(&statements, &txns, &alerts, &s.ctx.registry, today, app::gmail_state(st), &r.pending))
    })?;
    ok(o)
}

async fn cards(State(s): State<Arc<AppState>>) -> ApiResult {
    ok(&s.ctx.registry.cards)
}

/// The `card` query parameter, when it names a card in the registry.
fn card_param<'a>(s: &AppState, q: &'a HashMap<String, String>) -> Result<Option<&'a String>, ApiError> {
    match q.get("card").filter(|c| !c.is_empty()) {
        Some(c) if s.ctx.registry.get(c).is_none() => Err(not_found(format!("unknown card {c}"))),
        card => Ok(card),
    }
}

async fn statements(State(s): State<Arc<AppState>>, Query(q): Params) -> ApiResult {
    let (from, to) = (date_param(&q, "from")?, date_param(&q, "to")?);
    let card = card_param(&s, &q)?;
    let today = (s.today)();
    let rows = with_store(&s, |st| st.statements())?;
    let out: Vec<views::StatementSummary> = rows
        .iter()
        .filter(|st| views::in_range(st.statement_date, from, to))
        .map(|st| views::statement_summary(st, &s.ctx.registry, today))
        .filter(|sum| card.is_none_or(|c| sum.card_ids.contains(c)))
        .collect();
    ok(out)
}

async fn statement(State(s): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let today = (s.today)();
    let (stmt, txns) = with_store(&s, |st| Ok((st.statement(&id)?, st.statement_txns(&id)?)))?;
    let stmt = stmt.ok_or_else(|| not_found(format!("no statement {id}")))?;
    let mut v =
        serde_json::to_value(views::statement_summary(&stmt, &s.ctx.registry, today)).map_err(anyhow::Error::from)?;
    let txns: Vec<views::TxnView> = txns.iter().map(|t| views::txn_view(t, &s.ctx.registry)).collect();
    v["txns"] = serde_json::to_value(txns).map_err(anyhow::Error::from)?;
    Ok(Json(v))
}

#[derive(Deserialize, Default)]
struct PaidBody {
    paid_on: Option<String>,
}

async fn mark_paid(State(s): State<Arc<AppState>>, Path(id): Path<String>, body: Option<Json<PaidBody>>) -> ApiResult {
    let today = (s.today)();
    let paid_on = match body.and_then(|b| b.0.paid_on) {
        Some(d) => NaiveDate::parse_from_str(&d, "%Y-%m-%d").map_err(|_| bad_request("paid_on must be YYYY-MM-DD"))?,
        None => today,
    };
    let stmt = with_store(&s, |st| {
        if st.statement(&id)?.is_none() {
            return Ok(None);
        }
        st.mark_paid(&id, paid_on, "manual", Local::now().naive_local())?;
        st.statement(&id)
    })?
    .ok_or_else(|| not_found(format!("no statement {id}")))?;
    ok(views::statement_summary(&stmt, &s.ctx.registry, today))
}

async fn spend_monthly(State(s): State<Arc<AppState>>, Query(q): Params) -> ApiResult {
    let (from, to) = (month_param(&q, "from")?, month_param(&q, "to")?);
    let txns = with_store(&s, |st| st.all_txns())?;
    ok(views::monthly_spend(&txns, &s.ctx.registry, from, to))
}

/// Every transaction, or one card's when the query names `card`.
fn txns_for_card(s: &AppState, q: &HashMap<String, String>) -> Result<Vec<crate::store::StoredTxn>, ApiError> {
    let card = card_param(s, q)?;
    let all = with_store(s, |st| st.all_txns())?;
    Ok(match card {
        Some(c) => all.into_iter().filter(|t| views::card_id(t, &s.ctx.registry) == *c).collect(),
        None => all,
    })
}

async fn spend_categories(State(s): State<Arc<AppState>>, Query(q): Params) -> ApiResult {
    let month = month_param(&q, "month")?;
    let txns = txns_for_card(&s, &q)?;
    ok(views::category_spend(&txns, month))
}

async fn merchants_top(State(s): State<Arc<AppState>>, Query(q): Params) -> ApiResult {
    let (from, to) = (date_param(&q, "from")?, date_param(&q, "to")?);
    let limit = number_param(&q, "limit", 10, 100)?;
    let txns = txns_for_card(&s, &q)?;
    ok(views::top_merchants(&txns, from, to, limit))
}

#[derive(Deserialize)]
struct CategoryBody {
    category: String,
}

async fn set_category(
    State(s): State<Arc<AppState>>,
    Path(merchant): Path<String>,
    body: Option<Json<CategoryBody>>,
) -> ApiResult {
    let category = body
        .map(|b| b.0.category.trim().to_string())
        .filter(|c| !c.is_empty())
        .ok_or_else(|| bad_request("body must be { \"category\": \"...\" }"))?;
    let updated = with_store(&s, |st| st.set_merchant_category(&merchant, &category))?;
    ok(json!({ "updated": updated }))
}

async fn recurring(State(s): State<Arc<AppState>>) -> ApiResult {
    let txns = with_store(&s, |st| st.all_txns())?;
    ok(views::recurring(&txns, &s.ctx.registry))
}

async fn forecast(State(s): State<Arc<AppState>>) -> ApiResult {
    let txns = with_store(&s, |st| st.all_txns())?;
    ok(views::forecast(&txns, &s.ctx.registry, (s.today)()))
}

async fn charges(State(s): State<Arc<AppState>>, Query(q): Params) -> ApiResult {
    let (from, to) = (date_param(&q, "from")?, date_param(&q, "to")?);
    let txns = with_store(&s, |st| st.all_txns())?;
    ok(views::charges(&txns, &s.ctx.registry, from, to))
}

async fn rewards_monthly(State(s): State<Arc<AppState>>) -> ApiResult {
    let (statements, txns) = with_store(&s, |st| Ok((st.statements()?, st.all_txns()?)))?;
    ok(views::rewards_monthly(&statements, &txns, &s.ctx.registry))
}

async fn txns(State(s): State<Arc<AppState>>, Query(q): Params) -> ApiResult {
    let kind = match q.get("kind").filter(|k| !k.is_empty()) {
        Some(k) => Some(TxnKind::parse(k).ok_or_else(|| bad_request(format!("unknown kind {k}")))?),
        None => None,
    };
    let get = |k: &str| q.get(k).filter(|v| !v.is_empty()).cloned();
    let filter = TxnFilter {
        q: get("q"),
        card: get("card"),
        category: get("category"),
        kind,
        from: date_param(&q, "from")?,
        to: date_param(&q, "to")?,
    };
    let page = number_param(&q, "page", 1, usize::MAX)?;
    let page_size = number_param(&q, "page_size", 50, 5000)?;
    let all = with_store(&s, |st| st.all_txns())?;
    let rows = views::filter_txns(&all, &s.ctx.registry, &filter);
    let page_rows: Vec<views::TxnView> = rows
        .iter()
        .skip((page - 1).saturating_mul(page_size))
        .take(page_size)
        .map(|t| views::txn_view(t, &s.ctx.registry))
        .collect();
    ok(json!({ "rows": page_rows, "total": rows.len() }))
}

async fn pending_txns(State(s): State<Arc<AppState>>, Query(q): Params) -> ApiResult {
    let card = card_param(&s, &q)?;
    let r = with_store(&s, |st| {
        Ok(pending::reconcile(&st.alerts()?, &st.statements()?, &st.all_txns()?, &s.ctx.registry))
    })?;
    ok(pending::view(&r, &s.ctx.registry, card.map(String::as_str)))
}

async fn sync_now(State(s): State<Arc<AppState>>) -> ApiResult {
    let _running = s.sync_lock.lock().await;
    let state = s.clone();
    let outcome = tokio::task::spawn_blocking(move || -> anyhow::Result<SyncOutcome> {
        let mut store = state.ctx.open_store()?;
        let notifier = (state.notifier)();
        let connect = state.connect.clone();
        let passwords = crate::pdf::keychain_passwords();
        Ok(app::run_sync(&mut store, move || connect(), &passwords, Some(notifier.as_ref()), false, Local::now()))
    })
    .await
    .map_err(anyhow::Error::from)??;
    match outcome {
        SyncOutcome::Synced { report, .. } => {
            let errors: Vec<String> = report
                .items
                .iter()
                .filter_map(|i| match &i.outcome {
                    crate::sync::Outcome::Unparsed(r) => Some(format!("{}: {r}", i.message_id)),
                    _ => None,
                })
                .chain(report.errors.iter().cloned())
                .collect();
            ok(json!({
                "new_statements": report.new_statement_ids().len(),
                "new_alerts": report.alerts.len(),
                "errors": errors,
            }))
        }
        SyncOutcome::SignedOut { why, .. } => {
            Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, "gmail_signed_out", format!("{why}; run `cardwatch login`")))
        }
        SyncOutcome::Failed(e) => Err(ApiError(StatusCode::BAD_GATEWAY, "sync_failed", e)),
    }
}

#[derive(rust_embed::Embed)]
#[folder = "web/dist"]
#[allow_missing = true]
struct Web;

const PLACEHOLDER: &str = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>cardwatch</title>\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"></head>\
<body style=\"font-family: system-ui; max-width: 40rem; margin: 3rem auto; padding: 0 1rem\">\
<h1>cardwatch</h1><p>The dashboard is not built into this binary yet. The JSON API is live at \
<a href=\"/api/overview\">/api/overview</a>.</p></body></html>";

/// Static files from web/dist, with index.html for client-side routes.
async fn web(uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let file = Web::get(if path.is_empty() { "index.html" } else { path }).or_else(|| Web::get("index.html"));
    match file {
        Some(f) => {
            let mime = f.metadata.mimetype().to_string();
            ([(header::CONTENT_TYPE, mime)], f.data.into_owned()).into_response()
        }
        None => ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], PLACEHOLDER).into_response(),
    }
}

/// The next 09:00 local after `now`.
pub fn next_run(now: chrono::DateTime<Local>) -> chrono::DateTime<Local> {
    let nine = NaiveTime::from_hms_opt(9, 0, 0).expect("valid");
    let today = now.date_naive().and_time(nine);
    let target = if now.naive_local() < today { today } else { today + chrono::Duration::days(1) };
    Local.from_local_datetime(&target).earliest().unwrap_or(now + chrono::Duration::days(1))
}

async fn run_daily(state: &Arc<AppState>) {
    let _running = state.sync_lock.lock().await;
    let s = state.clone();
    let result = tokio::task::spawn_blocking(move || {
        let notifier = (s.notifier)();
        let connect = s.connect.clone();
        app::daily(&s.ctx, move || connect(), notifier.as_ref(), Local::now())
    })
    .await;
    match result {
        Ok(Ok(summary)) => eprintln!("{} daily: {summary}", Local::now().to_rfc3339()),
        Ok(Err(e)) => eprintln!("{} daily failed: {e:#}", Local::now().to_rfc3339()),
        Err(e) => eprintln!("{} daily panicked: {e}", Local::now().to_rfc3339()),
    }
}

/// Runs the daily job now and then at every 09:00. Checks the wall clock every few minutes, since
/// a sleeping Mac stops the monotonic clock that timers use.
async fn scheduler(state: Arc<AppState>) {
    loop {
        run_daily(&state).await;
        let due = next_run(Local::now());
        while Local::now() < due {
            tokio::time::sleep(Duration::from_secs(300).min((due - Local::now()).to_std().unwrap_or_default())).await;
        }
    }
}

/// Serve until killed. With `schedule` false, no sync or Discord message ever runs on its own.
pub fn serve(state: Arc<AppState>, schedule: bool) -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().max_blocking_threads(4).build()?;
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", state.port)).await?;
        eprintln!("cardwatch {} listening on http://127.0.0.1:{}", env!("CARGO_PKG_VERSION"), state.port);
        if schedule {
            tokio::spawn(scheduler(state.clone()));
        }
        axum::serve(listener, router(state)).await?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;
    use crate::cards::Registry;
    use crate::checks::fixtures::*;
    use crate::checks::run_checks;
    use crate::model::{Bank, Limits, Statement};
    use crate::notify::fake::Recorder;
    use crate::sync::fake::{FakeMailbox, meta};

    fn today() -> NaiveDate {
        d(2026, 12, 12)
    }

    struct Fixture {
        state: Arc<AppState>,
        _dir: TempDir,
    }

    struct TempDir(std::path::PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn fixture(connect: Connect) -> Fixture {
        let dir = std::env::temp_dir().join(format!("cardwatch-test-{}-{}", std::process::id(), rand_suffix()));
        let ctx = Ctx {
            db_path: dir.join("cardwatch.db"),
            registry: Registry::parse(crate::cards::SAMPLE).unwrap(),
            base_url: "http://127.0.0.1:7733".into(),
        };
        let mut store = ctx.open_store().unwrap();
        let aurora = Statement {
            card_last4s: vec!["1111".into()],
            ..S {
                txns: vec![debit(275000, "SWIGGY BANGALORE"), credit(410000, "BPPY PYMT"), debit(5900, "IGST")],
                previous: 410000,
                payments: 410000,
                purchases: 275000,
                finance: 5900,
                minimum: 20000,
                ..S::default()
            }
            .build()
        };
        let on_card = |s: &Statement, last4: &str| {
            let mut s = s.clone();
            s.txns.iter_mut().for_each(|t| t.card_last4 = last4.into());
            s
        };
        let aurora =
            Statement { limits: Some(Limits { total: 40000000, available: 39725000 }), ..on_card(&aurora, "1111") };
        let icici = Statement {
            bank: Bank::Icici,
            card_last4s: vec!["3333".into(), "4444".into()],
            limits: Some(Limits { total: 30000000, available: 29000000 }),
            ..on_card(&aurora, "3333")
        };
        let now = Local::now().naive_local();
        store.ingest("aurora", &aurora, &run_checks(&aurora), "f", None, now).unwrap();
        store.ingest("icici", &icici, &run_checks(&icici), "f", None, now).unwrap();
        let state = Arc::new(AppState {
            ctx,
            port: 7733,
            store: Mutex::new(store),
            today,
            connect,
            notifier: Arc::new(|| Box::new(Recorder::default())),
            sync_lock: tokio::sync::Mutex::new(()),
        });
        Fixture { state, _dir: TempDir(dir) }
    }

    fn rand_suffix() -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        N.fetch_add(1, Ordering::Relaxed)
    }

    /// One unreadable statement PDF and one alert email.
    fn empty_mailbox() -> Connect {
        Arc::new(|| {
            Ok(Box::new(FakeMailbox {
                messages: vec![(meta("m1", 1, "ICICI Bank Credit Card Statement", ""), vec![b"junk".to_vec()])],
                alerts: vec![(
                    meta("a1", 2, "Transaction alert for your ICICI Bank Credit Card", ""),
                    "Your ICICI Bank Credit Card XX3333 has been used for a transaction of INR 2,150.00 on \
                     Dec 12, 2026 at 14:05:00. Info: SHOP."
                        .into(),
                )],
                ..FakeMailbox::default()
            }))
        })
    }

    async fn call(
        f: &Fixture,
        method: &str,
        uri: &str,
        body: Option<Value>,
        host: &str,
        header: bool,
    ) -> (StatusCode, Value, String) {
        let mut req = axum::http::Request::builder().method(method).uri(uri).header("host", host);
        if header {
            req = req.header("x-cardwatch", "1");
        }
        if body.is_some() {
            req = req.header("content-type", "application/json");
        }
        let req = req.body(body.map_or_else(Body::empty, |b| Body::from(b.to_string()))).unwrap();
        let resp = router(f.state.clone()).oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        (status, serde_json::from_str(&text).unwrap_or(Value::Null), text)
    }

    async fn get(f: &Fixture, uri: &str) -> (StatusCode, Value) {
        let (s, v, _) = call(f, "GET", uri, None, "127.0.0.1:7733", false).await;
        (s, v)
    }

    #[tokio::test]
    async fn guards_reject_foreign_hosts_and_headerless_writes() {
        let f = fixture(empty_mailbox());
        let (s, v, _) = call(&f, "GET", "/api/health", None, "evil.example:7733", false).await;
        assert_eq!((s, v["error"]["code"].as_str()), (StatusCode::FORBIDDEN, Some("bad_host")));
        let (s, _, _) = call(&f, "GET", "/api/health", None, "localhost:7733", false).await;
        assert_eq!(s, StatusCode::OK);
        let (s, v, _) = call(&f, "POST", "/api/statements/aurora/paid", Some(json!({})), "127.0.0.1:7733", false).await;
        assert_eq!((s, v["error"]["code"].as_str()), (StatusCode::FORBIDDEN, Some("missing_header")));
    }

    #[tokio::test]
    async fn health_cards_and_overview() {
        let f = fixture(empty_mailbox());
        let (s, v) = get(&f, "/api/health").await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(
            (v["ok"].as_bool(), v["db_statements"].as_i64(), v["gmail_ok"].as_bool()),
            (Some(true), Some(2), Some(true))
        );

        let (_, cards) = get(&f, "/api/cards").await;
        let summit = cards.as_array().unwrap().iter().find(|c| c["id"] == "axis-summit").unwrap();
        assert_eq!(summit["active"], false);
        assert!(summit["color"].as_str().unwrap().starts_with('#'));

        let (_, o) = get(&f, "/api/overview").await;
        assert_eq!(o["total_outstanding"], 280900 * 2);
        assert_eq!(o["next_due"]["date"], "2026-12-13");
        assert_eq!(o["upcoming"].as_array().unwrap().len(), 2);
        assert_eq!(o["upcoming"][0]["due_state"], "due_tomorrow");
        assert!(o["alerts"].as_array().unwrap().iter().any(|a| a["level"] == "warn" && a["statement_id"] == "aurora"));
        assert_eq!(o["sync"], json!({ "last_gmail_sync": null, "gmail_ok": true }));
    }

    #[tokio::test]
    async fn statements_list_detail_and_paid() {
        let f = fixture(empty_mailbox());
        let (_, list) = get(&f, "/api/statements?card=icici-voyager-4444").await;
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert_eq!(list[0]["card_ids"], json!(["icici-voyager-3333", "icici-voyager-4444"]));
        assert_eq!(list[0]["product"], "ICICI Voyager");
        let (s, _) = get(&f, "/api/statements?card=nope").await;
        assert_eq!(s, StatusCode::NOT_FOUND);

        let (_, one) = get(&f, "/api/statements/aurora").await;
        assert_eq!(one["worst"], "warn");
        assert_eq!(one["txns"].as_array().unwrap().len(), 3);
        assert_eq!(one["txns"][0]["card_id"], "hdfc-aurora");
        assert_eq!(one["txns"][0]["merchant"], "SWIGGY BANGALORE");
        let (s, err) = get(&f, "/api/statements/missing").await;
        assert_eq!((s, err["error"]["code"].as_str()), (StatusCode::NOT_FOUND, Some("not_found")));

        let (s, paid, _) = call(
            &f,
            "POST",
            "/api/statements/aurora/paid",
            Some(json!({ "paid_on": "2026-12-10" })),
            "127.0.0.1:7733",
            true,
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!((paid["paid_on"].as_str(), paid["due_state"].as_str()), (Some("2026-12-10"), Some("paid")));
        let (s, _, _) =
            call(&f, "POST", "/api/statements/aurora/paid", Some(json!({ "paid_on": "bad" })), "127.0.0.1:7733", true)
                .await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        let (s, _, _) = call(&f, "POST", "/api/statements/aurora/paid", None, "127.0.0.1:7733", true).await;
        assert_eq!(s, StatusCode::OK);
    }

    #[tokio::test]
    async fn txns_search_pages_and_recategorize() {
        let f = fixture(empty_mailbox());
        let (_, page) = get(&f, "/api/txns?q=swiggy&page_size=1").await;
        assert_eq!((page["total"].as_i64(), page["rows"].as_array().unwrap().len()), (Some(2), 1));
        let (_, fees) = get(&f, "/api/txns?kind=tax").await;
        assert_eq!(fees["total"], 2);
        let (s, _) = get(&f, "/api/txns?kind=bogus").await;
        assert_eq!(s, StatusCode::BAD_REQUEST);

        let (s, v, _) = call(
            &f,
            "PUT",
            "/api/merchants/SWIGGY%20BANGALORE/category",
            Some(json!({ "category": "Treats" })),
            "127.0.0.1:7733",
            true,
        )
        .await;
        assert_eq!((s, v["updated"].as_i64()), (StatusCode::OK, Some(2)));
        let (_, cats) = get(&f, "/api/spend/categories?month=2026-11").await;
        assert_eq!(cats[0], json!({ "category": "Treats", "spend": 550000, "prev_month": 0 }));
    }

    #[tokio::test]
    async fn analytics_routes_return_contract_shapes() {
        let f = fixture(empty_mailbox());
        let (_, monthly) = get(&f, "/api/spend/monthly?from=2026-01&to=2026-12").await;
        assert_eq!(monthly[0], json!({ "month": "2026-11", "card_id": "hdfc-aurora", "spend": 280900 }));
        let (s, _) = get(&f, "/api/spend/monthly?from=11-2026").await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        let (_, top) = get(&f, "/api/merchants/top?limit=1&from=2026-11-01&to=2026-11-30").await;
        assert_eq!(top, json!([{ "merchant": "SWIGGY BANGALORE", "spend": 550000, "count": 2 }]));
        let (_, by_month) = get(&f, "/api/merchants/top?from=2026-11-01&to=2026-11").await;
        assert_eq!(by_month[0]["spend"], 550000);
        let (_, outside) = get(&f, "/api/merchants/top?from=2026-12-01&to=2026-12").await;
        assert_eq!(outside, json!([]));
        let (s, _) = get(&f, "/api/merchants/top?to=11/2026").await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        let (_, top) = get(&f, "/api/merchants/top?card=hdfc-aurora").await;
        assert_eq!(top[0], json!({ "merchant": "SWIGGY BANGALORE", "spend": 275000, "count": 1 }));
        let (_, cats) = get(&f, "/api/spend/categories?month=2026-11&card=icici-voyager-3333").await;
        assert_eq!(cats[0]["spend"], 275000);
        let (s, _) = get(&f, "/api/spend/categories?card=nope").await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        let (_, big) = get(&f, "/api/txns?page_size=2000&from=2026-11-01&to=2026-11-30").await;
        assert_eq!(big["rows"].as_array().unwrap().len(), 6);
        let (_, rec) = get(&f, "/api/recurring").await;
        assert_eq!(rec, json!({ "subscriptions": [], "emis": [], "annual_subscription_cost": 0 }));
        let (_, fc) = get(&f, "/api/forecast").await;
        assert_eq!((fc["month"].as_str(), fc["months_of_history"].as_i64()), (Some("2027-01"), Some(1)));
        let (_, ch) = get(&f, "/api/charges?from=2026-01-01").await;
        assert_eq!(ch["charges"].as_array().unwrap().len(), 2);
        assert_eq!(ch["yearly"], json!([{ "year": 2026, "total": 11800 }]));
        let (s, rw) = get(&f, "/api/rewards/monthly").await;
        assert_eq!((s, rw), (StatusCode::OK, json!([])));
        let (s, _) = get(&f, "/api/nope").await;
        assert_eq!(s, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn sync_route_reports_unparsed_and_signed_out() {
        let f = fixture(empty_mailbox());
        let (s, v, _) = call(&f, "POST", "/api/sync", None, "127.0.0.1:7733", true).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!((v["new_statements"].as_i64(), v["new_alerts"].as_i64()), (Some(0), Some(1)));
        assert!(v["errors"][0].as_str().unwrap().starts_with("m1: not a readable PDF"));
        let (_, p) = get(&f, "/api/pending").await;
        assert_eq!(p["rows"][0]["id"], "a1");
        assert_eq!(p["rows"][0]["card_id"], "icici-voyager-3333");

        let f = fixture(Arc::new(|| Err(GmailError::SignIn("invalid_grant".into()))));
        let (s, v, _) = call(&f, "POST", "/api/sync", None, "127.0.0.1:7733", true).await;
        assert_eq!((s, v["error"]["code"].as_str()), (StatusCode::SERVICE_UNAVAILABLE, Some("gmail_signed_out")));
        let (_, health) = get(&f, "/api/health").await;
        assert_eq!(health["gmail_ok"], false);
    }

    fn add_alerts(f: &Fixture) {
        use crate::alerts::{Alert, Channel};
        let alert = |id: &str, bank, last4: &str, date, amount, channel| Alert {
            id: id.into(),
            bank,
            card_last4: last4.into(),
            date,
            time: None,
            amount,
            merchant: "SHOP".into(),
            channel,
            available: None,
        };
        let store = f.state.store.lock().unwrap();
        for a in [
            alert("merged", Bank::Hdfc, "1111", d(2026, 11, 4), 275000, Channel::Card),
            Alert {
                time: Some("11:40:10".into()),
                ..alert("aurora", Bank::Hdfc, "1111", d(2026, 12, 1), 51200, Channel::Card)
            },
            alert("icici", Bank::Icici, "4444", d(2026, 12, 10), 215000, Channel::Card),
            alert("upi", Bank::Hdfc, "2222", d(2026, 12, 11), 70000, Channel::Upi),
            alert("declined", Bank::Hdfc, "1111", d(2026, 11, 10), 99900, Channel::Card),
            alert("unknown", Bank::Axis, "9999", d(2026, 12, 5), 100, Channel::Card),
        ] {
            store.record_alert(&a, 1).unwrap();
        }
    }

    #[tokio::test]
    async fn overview_reports_limit_use_from_the_newest_reading() {
        let f = fixture(empty_mailbox());
        add_alerts(&f);
        let alert = crate::alerts::Alert {
            id: "with-limit".into(),
            bank: Bank::Icici,
            card_last4: "3333".into(),
            date: d(2026, 12, 11),
            time: Some("10:00:00".into()),
            amount: 100,
            merchant: "SHOP".into(),
            channel: crate::alerts::Channel::Card,
            available: Some(26000000),
        };
        f.state.store.lock().unwrap().record_alert(&alert, 2).unwrap();
        let (_, o) = get(&f, "/api/overview").await;
        let limit =
            |id: &str| o["cards"].as_array().unwrap().iter().find(|c| c["card"]["id"] == id).unwrap()["limit"].clone();
        assert_eq!(
            limit("hdfc-aurora"),
            json!({ "total": 40000000, "available": 39725000, "used": 275000, "as_of": "2026-11-23", "source": "statement" })
        );
        let shared = json!({ "total": 30000000, "available": 26000000, "used": 4000000, "as_of": "2026-12-11", "source": "alert" });
        assert_eq!((limit("icici-voyager-3333"), limit("icici-voyager-4444")), (shared.clone(), shared));
        assert_eq!(limit("hdfc-comet"), Value::Null);
    }

    #[tokio::test]
    async fn overview_reports_fee_waiver_progress_without_unbilled_in_the_billed_figure() {
        let f = fixture(empty_mailbox());
        add_alerts(&f);
        let (_, o) = get(&f, "/api/overview").await;
        let card = |id: &str| o["cards"].as_array().unwrap().iter().find(|c| c["card"]["id"] == id).unwrap().clone();
        assert_eq!(
            card("hdfc-aurora")["fee_waiver"],
            json!({
                "fee": 200000,
                "target": 50000000,
                "billed": 275000,
                "unbilled": 51200,
                "year_start": "2026-04-15",
                "renews_on": "2027-04-15",
                "met": false
            })
        );
        assert_eq!(card("icici-voyager-3333")["fee_waiver"], Value::Null);
        assert_eq!(card("axis-summit")["fee_waiver"], Value::Null);
    }

    #[tokio::test]
    async fn pending_lists_alerts_no_statement_covers() {
        let f = fixture(empty_mailbox());
        add_alerts(&f);
        let (s, p) = get(&f, "/api/pending").await;
        assert_eq!(s, StatusCode::OK);
        let ids: Vec<&str> = p["rows"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["upi", "icici", "unknown", "aurora"]);
        assert_eq!(
            p["rows"][3],
            json!({ "id": "aurora", "card_id": "hdfc-aurora", "bank": "hdfc", "card_last4": "1111",
                    "date": "2026-12-01", "time": "11:40:10", "merchant": "SHOP", "amount": 51200, "channel": "card" })
        );
        assert_eq!((p["rows"][0]["channel"].as_str(), p["rows"][2]["card_id"].is_null()), (Some("upi"), true));
        assert_eq!((p["total"].as_i64(), p["not_posted"].as_i64()), (Some(70000 + 215000 + 100 + 51200), Some(1)));
        assert_eq!(
            p["by_card"],
            json!([
                { "card_id": "hdfc-aurora", "count": 1, "amount": 51200, "since": "2026-11-23" },
                { "card_id": "hdfc-meadow", "count": 1, "amount": 70000, "since": null },
                { "card_id": "icici-voyager-4444", "count": 1, "amount": 215000, "since": "2026-11-23" },
                { "card_id": null, "count": 1, "amount": 100, "since": null },
            ])
        );

        let (_, one) = get(&f, "/api/pending?card=icici-voyager-4444").await;
        assert_eq!((one["rows"].as_array().unwrap().len(), one["total"].as_i64()), (1, Some(215000)));
        assert_eq!(one["not_posted"], 0);
        let (s, _) = get(&f, "/api/pending?card=nope").await;
        assert_eq!(s, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn pending_shows_on_overview_cards_but_never_in_totals() {
        let f = fixture(empty_mailbox());
        let (_, before) = get(&f, "/api/overview").await;
        add_alerts(&f);
        let (_, o) = get(&f, "/api/overview").await;
        let card = |id: &str| o["cards"].as_array().unwrap().iter().find(|c| c["card"]["id"] == id).unwrap().clone();
        assert_eq!(card("hdfc-aurora")["pending"], json!({ "count": 1, "amount": 51200 }));
        assert_eq!(card("icici-voyager-3333")["pending"], json!({ "count": 0, "amount": 0 }));
        assert_eq!(card("icici-voyager-4444")["pending"], json!({ "count": 1, "amount": 215000 }));
        assert_eq!(o["total_outstanding"], before["total_outstanding"]);
        assert_eq!(o["upcoming"], before["upcoming"]);
        let (_, txns) = get(&f, "/api/txns").await;
        assert_eq!(txns["total"], 6);
    }

    #[tokio::test]
    async fn web_app_falls_back_to_index_or_placeholder() {
        let f = fixture(empty_mailbox());
        for path in ["/", "/statements/aurora"] {
            let (s, _, text) = call(&f, "GET", path, None, "127.0.0.1:7733", false).await;
            assert_eq!(s, StatusCode::OK);
            assert!(text.contains("<html"), "{path}");
        }
    }

    #[test]
    fn next_run_is_the_coming_nine_am() {
        let at = |h, m| Local.with_ymd_and_hms(2026, 12, 12, h, m, 0).unwrap();
        assert_eq!(next_run(at(8, 59)), at(9, 0));
        assert_eq!(next_run(at(9, 0)), Local.with_ymd_and_hms(2026, 12, 13, 9, 0, 0).unwrap());
    }
}
