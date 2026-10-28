//! Client behavior against a scripted local HTTP server: request shape, errors, retries.
use bloklake::{Client, LogField, LogFilter, Query, TransactionFilter};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct Reply {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}
fn ok(body: Vec<u8>) -> Reply {
    Reply {
        status: 200,
        headers: vec![],
        body,
    }
}
fn err(status: u16, code: &str, headers: Vec<(&'static str, String)>) -> Reply {
    Reply {
        status,
        headers,
        body: format!(r#"{{"error":{{"code":"{code}","message":"{code}"}}}}"#).into_bytes(),
    }
}
fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// Serves `replies` in order; records (method + path, body) of each request.
async fn serve(replies: Vec<Reply>) -> (String, Arc<Mutex<Vec<(String, Value)>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        for r in replies {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 65536];
            let (head, body) = loop {
                let n = s.read(&mut chunk).await.unwrap();
                buf.extend_from_slice(&chunk[..n]);
                if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buf[..p]).to_string();
                    let len = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length: ")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    while buf.len() < p + 4 + len {
                        let n = s.read(&mut chunk).await.unwrap();
                        buf.extend_from_slice(&chunk[..n]);
                    }
                    break (head, buf[p + 4..p + 4 + len].to_vec());
                }
            };
            let line = head.lines().next().unwrap().to_string();
            log.lock()
                .unwrap()
                .push((line, serde_json::from_slice(&body).unwrap_or(Value::Null)));
            let mut out = format!(
                "HTTP/1.1 {} X\r\ncontent-length: {}\r\nconnection: close\r\n",
                r.status,
                r.body.len()
            );
            for (k, v) in &r.headers {
                out.push_str(&format!("{k}: {v}\r\n"));
            }
            out.push_str("\r\n");
            s.write_all(out.as_bytes()).await.unwrap();
            s.write_all(&r.body).await.unwrap();
            s.shutdown().await.ok();
        }
    });
    (url, seen)
}

#[tokio::test]
async fn query_shape_and_typed_rows() {
    let (url, seen) = serve(vec![ok(fixture("eth-logs-only.arrows"))]).await;
    let client = Client::builder()
        .base_url(&url)
        .api_key("bl_live_test")
        .build()
        .unwrap();
    let q = Query::new()
        .from_block(19_426_000)
        .to_block(19_426_009)
        .log(LogFilter::new().address(["0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48"]))
        .transaction(TransactionFilter::new().status(true).types([2, 3]))
        .log_fields([
            LogField::BlockNumber,
            LogField::LogIndex,
            LogField::Data,
            LogField::Topics,
        ]);
    let page = client.query(&q).await.unwrap();
    let (line, body) = seen.lock().unwrap()[0].clone();
    assert!(line.starts_with("POST /query "), "{line}");
    assert_eq!(
        body["fields"],
        serde_json::json!({"log": {"blockNumber": true, "logIndex": true, "data": true, "topics": true}})
    );
    assert_eq!(body["transactions"], serde_json::json!([{"status": 1, "type": [2, 3]}]));
    assert_eq!(
        body["logs"][0]["address"][0],
        "0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48"
    );
    assert!(body.get("joinTransactions").is_none());
    assert_eq!(page.logs.len(), 85);
    assert_eq!(page.logs[0].block_number, Some(19_426_000));
    assert_eq!(page.meta.unwrap().next_block, 19_426_010);
}

#[tokio::test]
async fn api_errors_are_not_retried() {
    let (url, seen) = serve(vec![err(400, "invalid_query", vec![("x-request-id", "req-1".into())])]).await;
    let client = Client::builder().base_url(&url).build().unwrap();
    let e = client
        .query(&Query::new().block_fields([bloklake::BlockField::Number]))
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.code.as_str(), e.request_id.as_deref(), e.retryable()),
        (400, "invalid_query", Some("req-1"), false)
    );
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn rate_limits_busy_servers_and_truncation_are_retried() {
    let full = fixture("eth-logs-only.arrows");
    let (url, seen) = serve(vec![
        err(429, "rate_limited", vec![("retry-after", "0".into())]),
        err(503, "unavailable", vec![("retry-after", "0".into())]),
        ok(full[..3000].to_vec()),
        ok(full),
    ])
    .await;
    let client = Client::builder().base_url(&url).max_retries(3).build().unwrap();
    let q = Query::new().log(LogFilter::new()).log_fields([LogField::BlockNumber]);
    let page = tokio::time::timeout(std::time::Duration::from_secs(10), client.query(&q))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(seen.lock().unwrap().len(), 4);
    assert_eq!(page.logs.len(), 85);
}

#[tokio::test]
async fn status_and_sets() {
    let j = |v: Value| ok(v.to_string().into_bytes());
    let (url, seen) = serve(vec![
        j(serde_json::json!({"chain_id": 1, "first_block": 0, "archive_height": 100, "finalized_block": 90})),
        j(serde_json::json!({"set_id": "0xab", "size": 2, "created": true})),
        Reply {
            status: 204,
            headers: vec![],
            body: vec![],
        },
    ])
    .await;
    let client = Client::builder().base_url(&url).build().unwrap();
    let s = client.status().await.unwrap();
    assert_eq!(
        (s.chain_id, s.first_block, s.archive_height, s.finalized_block),
        (1, Some(0), Some(100), Some(90))
    );
    let c = client.create_set("address", ["0x01"], Some("0xaa")).await.unwrap();
    assert_eq!((c.set_id.as_str(), c.size, c.created), ("0xab", 2, true));
    client.delete_set("0xab").await.unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen[1].1,
        serde_json::json!({"kind": "address", "values": ["0x01"], "basedOn": "0xaa"})
    );
    assert!(seen[2].0.starts_with("DELETE /v1/sets/0xab "));
}

#[test]
fn builder_needs_chain_or_base_url() {
    assert_eq!(Client::builder().build().unwrap_err().code, "config");
    assert_eq!(
        Client::builder().chain("rh").build().unwrap().base_url(),
        "https://api.bloklake.com/v1/chains/rh"
    );
}

#[tokio::test]
async fn paginate_sends_strict_fields_with_every_page() {
    let (url, seen) = serve(vec![
        ok(fixture("eth-logs-only.arrows")),
        ok(fixture("eth-logs-only.arrows")),
    ])
    .await;
    let client = Client::builder().base_url(&url).build().unwrap();
    let q = Query::new()
        .from_block(19_426_000)
        .to_block(19_426_019)
        .strict_fields()
        .log(LogFilter::new())
        .log_fields([LogField::BlockNumber]);
    let mut pages = client.paginate(&q);
    pages.next().await.unwrap().unwrap();
    pages.next().await.unwrap().unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].1["strictFields"], true);
    assert!(seen[0].1.get("fields").is_some());
    assert!(seen[1].1["queryId"].as_str().unwrap().starts_with("0x"));
    assert!(seen[1].1.get("fields").is_none());
    assert_eq!(seen[1].1["strictFields"], true);
}
