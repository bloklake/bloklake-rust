# bloklake

The official Rust client for the [Bloklake](https://docs.bloklake.com) API.

- **Typed queries**: build filters with typed builders and choose columns with field enums.
- **Typed or JSON rows**: responses travel as Apache Arrow (about 2–2.5× smaller than JSON, so
  cheaper) and are decoded here into typed structs (`Client::query`) or JSON objects identical
  to the server's `/query/json` (`Client::query_raw`).
- **Pagination, retries and integrity built in**: follows `next_block`, reuses prepared
  queries, retries rate limits and busy servers, and refuses truncated responses.

```toml
[dependencies]
bloklake = "0.1"
tokio = { version = "1", features = ["full"] }
```

## Quick start

```rust
use bloklake::{Client, LogField, LogFilter, Query};

#[tokio::main]
async fn main() -> bloklake::Result<()> {
    let client = Client::builder().chain("eth").build()?; // API key from BLOKLAKE_API_KEY

    let query = Query::new()
        .from_block(19_426_000)
        .to_block(19_426_009)
        .log(LogFilter::new()
            .address(["0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48"])
            .topic0(["0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef"]))
        .log_fields([LogField::BlockNumber, LogField::TransactionHash, LogField::Topic1, LogField::Topic2, LogField::Data]);

    let page = client.query(&query).await?;
    for log in &page.logs {
        println!("{:?} {:?}", log.block_number, log.data); // Option<u64>, Option<String>
    }
    println!("next: {}", page.meta.unwrap().next_block);
    Ok(())
}
```

## Reading a whole range

```rust
let mut pages = client.paginate(&query); // until to_block, or the chain head if unset
while let Some(page) = pages.next().await? {
    store(&page.logs);
}
```

After the first page only the prepared-query id is sent; if it expired, the full query is sent
again. `pages.next_raw()` gives JSON rows instead. `client.collect(&query)` merges all pages.

## Typed rows or JSON

- `query` and `Paginator::next` return a `Page` with `Vec<Log>`, `Vec<Transaction>` and
  `Vec<Block>`. Every field is an `Option`: `None` when not selected or null.
- `query_raw` and `Paginator::next_raw` return a `RawPage` whose rows are `serde_json::Map`s
  exactly as `/query/json` returns them, with only the selected keys and explicit nulls.
  `RawPage::typed()` converts.

Values follow the API's JSON encoding:

| Field kind | Rust | JSON |
|---|---|---|
| block numbers, indexes, gas, timestamps | `u64` / `u32` / `u8` | number |
| amounts (`value`, gas prices, fees, uint256) | `String` (decimal; parse to `u128` or a bigint) | decimal string |
| hashes, addresses, topics, `input`, `data` | `String` (`0x` hex) | `0x` hex string |
| `withdrawals`, `access_list`, `authorization_list` | `Vec<Withdrawal>` etc. | array of objects |

## Other calls

```rust
let set = client.create_set("address", pools, None).await?; // idempotent
let q = Query::new()
    .log(LogFilter::new().address_set(&set.set_id).topic0([SWAP]))
    .log_fields([LogField::Address, LogField::Data]);
client.get_set(&set.set_id).await?;
client.delete_set(&set.set_id).await?;

client.prepare(&query).await?; // Prepared { query_id, expires_in }
client.status().await?;        // ChainStatus { chain_id, first_block, archive_height, finalized_block }, free
client.schema().await?;        // serde_json::Value, free
client.account().await?;       // plan, rps, balance or usage, free
```

## Errors

Every call returns `bloklake::Result<T>`. `Error` has `status` (0 for client-side failures),
`code` (`invalid_query`, `rate_limited`, `balance_exhausted`, `truncated`, …), `message`,
`retry_after` and `request_id`. The client retries `429`, `503`, `5xx`, network errors and
truncated responses itself, up to `max_retries` (default 4), honoring `Retry-After`. See
[Errors](https://docs.bloklake.com/api-reference/errors).

## Options

```rust
Client::builder()
    .api_key("bl_live_…")  // default: BLOKLAKE_API_KEY
    .chain("rh")           // or .base_url("https://api.bloklake.com/v1/chains/rh")
    .max_retries(4)
    .timeout(std::time::Duration::from_secs(120))
    .build()?;
```

## Development

```bash
cargo test
cargo clippy --all-targets -- -D warnings
BLOKLAKE_TEST_URL=https://api.bloklake.com/v1/chains/eth BLOKLAKE_API_KEY=… cargo test --test live
python3 scripts/generate.py && cargo fmt   # regenerate src/fields.rs after updating scripts/schema.json
```

The fixture tests decode recorded Arrow responses and compare them with the server's own
`/query/json` output for the same requests, field by field.

## License

MIT
