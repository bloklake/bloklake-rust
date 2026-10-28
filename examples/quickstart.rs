//! The README's quick start. Run: `BLOKLAKE_API_KEY=… cargo run --example quickstart`
use bloklake::{Client, LogField, LogFilter, Query};

#[tokio::main]
async fn main() -> bloklake::Result<()> {
    let client = match std::env::var("BLOKLAKE_URL") {
        Ok(url) => Client::builder().base_url(url).build()?, // e.g. a local server
        Err(_) => Client::builder().chain("eth").build()?,   // API key from BLOKLAKE_API_KEY
    };

    let query = Query::new()
        .from_block(19_426_000)
        .to_block(19_426_009)
        .log(
            LogFilter::new()
                .address(["0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48"])
                .topic0(["0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef"]),
        )
        .log_fields([
            LogField::BlockNumber,
            LogField::TransactionHash,
            LogField::Topic1,
            LogField::Topic2,
            LogField::Data,
        ]);

    let page = client.query(&query).await?;
    for log in &page.logs {
        println!("{:?} {:?}", log.block_number, log.data); // Option<u64>, Option<String>
    }
    println!("next: {}", page.meta.unwrap().next_block);
    Ok(())
}
