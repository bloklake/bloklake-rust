use crate::decode::decode_arrow;
use crate::error::{Error, Result};
use crate::fields::{Block, Log, Transaction};
use crate::query::Query;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::time::Duration;

/// What a response says about itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageMeta {
    /// First block this page covers.
    pub from_block: u64,
    /// Last block this page covers (after clamping to the head and pagination).
    pub to_block: u64,
    /// `from_block` for the next page.
    pub next_block: u64,
    /// Rows in this page, across row types.
    pub objects: u64,
    /// The chain head at query time.
    pub archive_height: u64,
    /// The newest final block at query time; rows at or below it never change.
    pub finalized_block: Option<u64>,
    /// Hash of `to_block` when it is above `finalized_block` (compare it to detect reorgs).
    pub to_block_hash: Option<String>,
    /// Prepared-query id of this query's filter.
    pub query_id: String,
    /// Selected fields this chain doesn't have, as `<row type>.<column>`.
    pub unavailable_fields: Vec<String>,
}

impl PageMeta {
    fn from_metadata(m: &HashMap<String, String>) -> Result<Self> {
        let num = |k: &str| m.get(k).filter(|v| !v.is_empty()).and_then(|v| v.parse::<u64>().ok());
        let req = |k: &str| num(k).ok_or_else(|| Error::client("decode", format!("response metadata lacks {k}")));
        Ok(Self {
            from_block: req("bl.from_block")?,
            to_block: req("bl.to_block")?,
            next_block: req("bl.next_block")?,
            objects: req("bl.objects")?,
            archive_height: req("bl.archive_height")?,
            finalized_block: num("bl.finalized_block"),
            to_block_hash: m.get("bl.to_block_hash").filter(|v| !v.is_empty()).cloned(),
            query_id: m.get("bl.query_id_template").cloned().unwrap_or_default(),
            unavailable_fields: m
                .get("bl.unavailable_fields")
                .map(|s| s.split(',').filter(|x| !x.is_empty()).map(String::from).collect())
                .unwrap_or_default(),
        })
    }
}

/// One response with typed rows. A row field is `None` when not selected or null.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub logs: Vec<Log>,
    pub transactions: Vec<Transaction>,
    pub blocks: Vec<Block>,
    pub meta: Option<PageMeta>,
}

/// One response with rows as JSON objects, exactly as `/query/json` would return them
/// (selected fields only, nulls kept).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawPage {
    pub logs: Vec<Map<String, Value>>,
    pub transactions: Vec<Map<String, Value>>,
    pub blocks: Vec<Map<String, Value>>,
    pub meta: Option<PageMeta>,
}

impl RawPage {
    /// Convert the rows into the typed structs.
    pub fn typed(self) -> Result<Page> {
        fn conv<T: DeserializeOwned>(rows: Vec<Map<String, Value>>) -> Result<Vec<T>> {
            rows.into_iter()
                .map(|r| serde_json::from_value(Value::Object(r)).map_err(|e| Error::client("decode", e.to_string())))
                .collect()
        }
        Ok(Page {
            logs: conv(self.logs)?,
            transactions: conv(self.transactions)?,
            blocks: conv(self.blocks)?,
            meta: self.meta,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ChainStatus {
    pub chain_id: u64,
    /// Lowest block served.
    pub first_block: Option<u64>,
    /// Newest block served.
    pub archive_height: Option<u64>,
    pub finalized_block: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Account {
    pub key_id: String,
    pub project_id: String,
    /// `payg`, `standard` or `custom`.
    pub plan: String,
    /// `active`, `suspended` or `revoked`.
    pub status: String,
    pub rps: u64,
    /// Pay-as-you-go balance in millionths of a dollar; `None` on a subscription.
    pub balance_micro: Option<i64>,
    pub bytes_used: Option<u64>,
    pub quota_bytes: Option<u64>,
    pub usage_period: Option<String>,
    pub blocked_for_secs: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SetCreated {
    pub set_id: String,
    pub size: u64,
    pub created: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SetInfo {
    pub set_id: String,
    pub kind: String,
    pub size: u64,
    pub created_at: u64,
    pub last_used_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Prepared {
    pub query_id: String,
    pub expires_in: u64,
}

/// Builds a [`Client`].
#[derive(Clone, Debug, Default)]
pub struct ClientBuilder {
    api_key: Option<String>,
    chain: Option<String>,
    base_url: Option<String>,
    max_retries: Option<u32>,
    timeout: Option<Duration>,
}

impl ClientBuilder {
    /// `bl_live_…`; defaults to the `BLOKLAKE_API_KEY` environment variable.
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(key.into());
        self
    }
    /// Chain name in URLs: `"eth"`, `"rh"`. Ignored when `base_url` is set.
    pub fn chain(mut self, chain: impl Into<String>) -> Self {
        self.chain = Some(chain.into());
        self
    }
    /// Full base URL of one chain, e.g. `https://api.bloklake.com/v1/chains/eth`.
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = Some(url.into());
        self
    }
    /// Retries for rate limits (429), busy servers (503), 5xx and broken connections. Default 4.
    pub fn max_retries(mut self, n: u32) -> Self {
        self.max_retries = Some(n);
        self
    }
    /// Per-request timeout. Default 120 s.
    pub fn timeout(mut self, t: Duration) -> Self {
        self.timeout = Some(t);
        self
    }
    pub fn build(self) -> Result<Client> {
        let base_url = match (self.base_url, self.chain) {
            (Some(u), _) => u,
            (None, Some(c)) => format!("https://api.bloklake.com/v1/chains/{c}"),
            (None, None) => return Err(Error::client("config", "pass a chain (\"eth\", \"rh\") or a base_url")),
        };
        let timeout = self.timeout.unwrap_or(Duration::from_secs(120));
        let http = reqwest::Client::builder()
            .user_agent(concat!("bloklake-rust/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .timeout(timeout)
            .build()
            .map_err(|e| Error::client("config", e.to_string()))?;
        Ok(Client {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: self.api_key.or_else(|| std::env::var("BLOKLAKE_API_KEY").ok()),
            max_retries: self.max_retries.unwrap_or(4),
        })
    }
}

/// A Bloklake client for one chain. Queries travel as Apache Arrow and are decoded here into
/// JSON values or typed rows.
///
/// ```no_run
/// # async fn run() -> bloklake::Result<()> {
/// use bloklake::{Client, Query, LogFilter, LogField};
/// let client = Client::builder().chain("eth").build()?;
/// let query = Query::new()
///     .from_block(19_426_000)
///     .to_block(19_427_499)
///     .log(LogFilter::new().address(["0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48"]))
///     .log_fields([LogField::BlockNumber, LogField::Data]);
/// let mut pages = client.paginate(&query);
/// while let Some(page) = pages.next().await? {
///     for log in &page.logs {
///         println!("{:?} {:?}", log.block_number, log.data);
///     }
/// }
/// # Ok(()) }
/// ```
#[derive(Clone, Debug)]
pub struct Client {
    http: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
    max_retries: u32,
}

impl Client {
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// The chain's base URL.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    // ---- queries ---------------------------------------------------------------------------

    /// Run a query and return one page of typed rows. Use `meta.next_block` to continue, or
    /// [`Client::paginate`].
    pub async fn query(&self, q: &Query) -> Result<Page> {
        self.query_raw(q).await?.typed()
    }

    /// Like [`Client::query`], with rows as JSON objects identical to `/query/json`.
    pub async fn query_raw(&self, q: &Query) -> Result<RawPage> {
        self.query_value(&serde_json::to_value(q).expect("a query serializes"))
            .await
    }

    async fn query_value(&self, body: &Value) -> Result<RawPage> {
        self.with_retries(|| async {
            let bytes = self
                .send(reqwest::Method::POST, "/query", Some(body))
                .await?
                .bytes()
                .await
                .map_err(|e| Error::client("truncated", format!("response ended early: {e}")))?;
            let (mut rows, meta) = decode_arrow(&bytes)?;
            Ok(RawPage {
                logs: rows.remove("logs").unwrap_or_default(),
                transactions: rows.remove("transactions").unwrap_or_default(),
                blocks: rows.remove("blocks").unwrap_or_default(),
                meta: Some(PageMeta::from_metadata(&meta)?),
            })
        })
        .await
    }

    /// Every page of a query, following `next_block` until `to_block` (or the chain head when
    /// `to_block` is unset). After the first page only the prepared-query id is sent; if it
    /// expired, the full filter is sent again.
    pub fn paginate<'a>(&'a self, q: &'a Query) -> Paginator<'a> {
        Paginator {
            client: self,
            query: q,
            from: q.from_block.unwrap_or(0),
            query_id: None,
            done: false,
        }
    }

    /// All pages of a query merged into one. Mind memory for large ranges; prefer `paginate`.
    pub async fn collect(&self, q: &Query) -> Result<Page> {
        let mut pages = self.paginate(q);
        let mut merged = Page::default();
        while let Some(p) = pages.next().await? {
            merged.logs.extend(p.logs);
            merged.transactions.extend(p.transactions);
            merged.blocks.extend(p.blocks);
            merged.meta = Some(match (merged.meta.take(), p.meta) {
                (Some(first), Some(last)) => PageMeta {
                    from_block: first.from_block,
                    objects: first.objects + last.objects,
                    ..last
                },
                (_, last) => last.expect("every page has metadata"),
            });
        }
        Ok(merged)
    }

    // ---- sets and prepared queries -------------------------------------------------------------

    /// Store addresses (`kind = "address"`, 20 bytes) or topics (`"topic"`, 32 bytes).
    /// Idempotent: the same values always give the same id.
    pub async fn create_set<I, S>(&self, kind: &str, values: I, based_on: Option<&str>) -> Result<SetCreated>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut body =
            serde_json::json!({"kind": kind, "values": values.into_iter().map(Into::into).collect::<Vec<String>>()});
        if let Some(b) = based_on {
            body["basedOn"] = b.into();
        }
        self.json(reqwest::Method::POST, "/v1/sets", Some(&body)).await
    }

    pub async fn get_set(&self, set_id: &str) -> Result<SetInfo> {
        self.json(reqwest::Method::GET, &format!("/v1/sets/{set_id}"), None)
            .await
    }

    pub async fn delete_set(&self, set_id: &str) -> Result<()> {
        self.with_retries(|| async {
            self.send(reqwest::Method::DELETE, &format!("/v1/sets/{set_id}"), None)
                .await
                .map(drop)
        })
        .await
    }

    /// Register a query's filter and get its id without running it (the range is ignored).
    pub async fn prepare(&self, q: &Query) -> Result<Prepared> {
        let mut body = serde_json::to_value(q).expect("a query serializes");
        if let Some(o) = body.as_object_mut() {
            for k in ["fromBlock", "toBlock", "maxObjects"] {
                o.remove(k);
            }
        }
        self.json(reqwest::Method::POST, "/v1/queries", Some(&body)).await
    }

    // ---- chain and account ---------------------------------------------------------------------

    /// The block range served and the finalized block. Free.
    pub async fn status(&self) -> Result<ChainStatus> {
        self.json(reqwest::Method::GET, "/status", None).await
    }

    /// Every field and whether this chain has it (`GET /v1/schema`). Free.
    pub async fn schema(&self) -> Result<Value> {
        self.json(reqwest::Method::GET, "/v1/schema", None).await
    }

    /// The key's plan, limits and balance or usage. Free and not rate limited.
    pub async fn account(&self) -> Result<Account> {
        self.json(reqwest::Method::GET, "/v1/account", None).await
    }

    // ---- transport -----------------------------------------------------------------------------

    async fn json<T: DeserializeOwned>(&self, method: reqwest::Method, path: &str, body: Option<&Value>) -> Result<T> {
        self.with_retries(|| async {
            let resp = self.send(method.clone(), path, body).await?;
            resp.json::<T>()
                .await
                .map_err(|e| Error::client("decode", e.to_string()))
        })
        .await
    }

    async fn send(&self, method: reqwest::Method, path: &str, body: Option<&Value>) -> Result<reqwest::Response> {
        let mut req = self.http.request(method, format!("{}{path}", self.base_url));
        if let Some(k) = &self.api_key {
            req = req.bearer_auth(k);
        }
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| Error::client(if e.is_timeout() { "timeout" } else { "network" }, e.to_string()))?;
        let status = resp.status();
        if status.is_success() {
            return Ok(resp);
        }
        let header = |n: &str| resp.headers().get(n).and_then(|v| v.to_str().ok()).map(String::from);
        let retry_after = header("retry-after")
            .and_then(|v| v.parse::<f64>().ok())
            .map(Duration::from_secs_f64);
        let request_id = header("x-request-id");
        #[derive(Deserialize)]
        struct Body {
            error: Option<ErrBody>,
        }
        #[derive(Deserialize)]
        struct ErrBody {
            code: Option<String>,
            message: Option<String>,
        }
        let reason = status.canonical_reason().unwrap_or("").to_string();
        let err = resp.json::<Body>().await.ok().and_then(|b| b.error);
        Err(Error {
            status: status.as_u16(),
            code: err
                .as_ref()
                .and_then(|e| e.code.clone())
                .unwrap_or_else(|| "http_error".into()),
            message: err.and_then(|e| e.message).unwrap_or(reason),
            retry_after,
            request_id,
        })
    }

    async fn with_retries<T, F, Fut>(&self, f: F) -> Result<T>
    where
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<T>>,
    {
        let mut attempt = 0u32;
        loop {
            match f().await {
                Ok(v) => return Ok(v),
                Err(e) if e.retryable() && attempt < self.max_retries => {
                    let backoff = Duration::from_millis(1000u64.saturating_mul(1 << attempt.min(5)).min(30_000));
                    tokio::time::sleep(e.retry_after.unwrap_or(backoff)).await;
                    attempt += 1;
                }
                Err(e) => return Err(e),
            }
        }
    }
}

/// The pages of a query; see [`Client::paginate`].
pub struct Paginator<'a> {
    client: &'a Client,
    query: &'a Query,
    from: u64,
    query_id: Option<String>,
    done: bool,
}

impl Paginator<'_> {
    /// The next page as typed rows, or `None` when the range is covered.
    pub async fn next(&mut self) -> Result<Option<Page>> {
        Ok(match self.next_raw().await? {
            Some(raw) => Some(raw.typed()?),
            None => None,
        })
    }

    /// The next page as JSON rows, or `None` when the range is covered.
    pub async fn next_raw(&mut self) -> Result<Option<RawPage>> {
        if self.done {
            return Ok(None);
        }
        loop {
            let mut body = match &self.query_id {
                Some(id) => serde_json::json!({"queryId": id}),
                None => serde_json::to_value(self.query).expect("a query serializes"),
            };
            body["fromBlock"] = self.from.into();
            if let Some(t) = self.query.to_block {
                body["toBlock"] = t.into();
            }
            if let Some(m) = self.query.max_objects {
                body["maxObjects"] = m.into();
            }
            if self.query.strict_fields {
                body["strictFields"] = true.into();
            }
            match self.client.query_value(&body).await {
                Ok(page) => {
                    let meta = page.meta.as_ref().expect("every page has metadata");
                    self.query_id = Some(meta.query_id.clone()).filter(|s| !s.is_empty());
                    let end = self
                        .query
                        .to_block
                        .map_or(meta.archive_height, |t| t.min(meta.archive_height));
                    if meta.next_block > end {
                        self.done = true;
                    }
                    self.from = meta.next_block;
                    return Ok(Some(page));
                }
                // expired, or a server that never saw it: send the full filter again
                Err(e) if e.code == "unknown_query_id" && self.query_id.is_some() => self.query_id = None,
                Err(e) => return Err(e),
            }
        }
    }
}
