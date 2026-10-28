//! Against a real server:
//! `BLOKLAKE_TEST_URL=https://api.bloklake.com/v1/chains/eth BLOKLAKE_API_KEY=… cargo test --test live`
//! Does nothing when BLOKLAKE_TEST_URL is unset. Uses Ethereum blocks 19426000..19427499.
use bloklake::{BlockField, Client, LogField, LogFilter, Query, TransactionField, TransactionFilter};
use serde_json::Value;

const TRANSFER: &str = "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef";
const USDC: &str = "0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48";

fn url() -> Option<String> {
    std::env::var("BLOKLAKE_TEST_URL").ok()
}

#[tokio::test]
async fn every_field_matches_query_json() {
    let Some(url) = url() else { return };
    let client = Client::builder().base_url(&url).build().unwrap();
    let q = Query::new()
        .from_block(19_426_597)
        .to_block(19_426_597)
        .transaction(TransactionFilter::new())
        .log(LogFilter::new().address([USDC]))
        .log_fields(LogField::ALL.iter().copied())
        .transaction_fields(TransactionField::ALL.iter().copied())
        .block_fields(BlockField::ALL.iter().copied());
    let raw = client.query_raw(&q).await.unwrap();
    let mut req = reqwest::Client::new().post(format!("{url}/query/json")).json(&q);
    if let Ok(k) = std::env::var("BLOKLAKE_API_KEY") {
        req = req.bearer_auth(k);
    }
    let expected: Value = req.send().await.unwrap().json().await.unwrap();
    let arr =
        |rows: &Vec<serde_json::Map<String, Value>>| Value::Array(rows.iter().cloned().map(Value::Object).collect());
    assert_eq!(arr(&raw.transactions), expected["transactions"]);
    assert_eq!(arr(&raw.logs), expected["logs"]);
    assert_eq!(arr(&raw.blocks), expected["blocks"]);
    assert!(client.query(&q).await.is_ok(), "typed rows accept every field");
}

#[tokio::test]
async fn paginate_covers_the_range_once() {
    let Some(url) = url() else { return };
    let client = Client::builder().base_url(&url).build().unwrap();
    let q = Query::new()
        .from_block(19_426_000)
        .to_block(19_427_499)
        .max_objects(2000)
        .log(LogFilter::new().address([USDC]).topic0([TRANSFER]))
        .log_fields([LogField::BlockNumber, LogField::LogIndex]);
    let mut pages = client.paginate(&q);
    let (mut expect_from, mut rows, mut n) = (19_426_000u64, 0usize, 0);
    while let Some(p) = pages.next().await.unwrap() {
        let m = p.meta.unwrap();
        assert_eq!(m.from_block, expect_from);
        expect_from = m.next_block;
        rows += p.logs.len();
        n += 1;
    }
    assert_eq!(expect_from, 19_427_500);
    assert!(n > 5, "{n} pages");
    let all = client
        .collect(&Query {
            max_objects: None,
            ..q.clone()
        })
        .await
        .unwrap();
    assert_eq!(all.logs.len(), rows);
    let s = client.status().await.unwrap();
    assert!(s.first_block.unwrap() <= 19_426_000 && s.archive_height.unwrap() >= 19_427_499);
}
