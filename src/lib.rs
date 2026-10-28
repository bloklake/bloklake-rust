//! Client for the [Bloklake](https://docs.bloklake.com) API.
//!
//! You build queries with typed filters and field enums; the response travels as Apache Arrow
//! and is decoded here, client-side, into typed rows ([`Client::query`]) or JSON objects that
//! match the server's `/query/json` exactly ([`Client::query_raw`]).
//!
//! ```no_run
//! # async fn run() -> bloklake::Result<()> {
//! use bloklake::{Client, Query, LogFilter, LogField};
//!
//! let client = Client::builder().chain("eth").build()?; // key from BLOKLAKE_API_KEY
//! let query = Query::new()
//!     .from_block(19_426_000)
//!     .to_block(19_426_009)
//!     .log(LogFilter::new()
//!         .address(["0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48"])
//!         .topic0(["0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef"]))
//!     .log_fields([LogField::BlockNumber, LogField::Topic1, LogField::Topic2, LogField::Data]);
//!
//! let page = client.query(&query).await?;
//! for log in &page.logs {
//!     println!("{:?} {:?}", log.block_number, log.data);
//! }
//! # Ok(()) }
//! ```

mod client;
mod decode;
mod error;
pub mod fields;
mod query;

pub use client::{
    Account, ChainStatus, Client, ClientBuilder, Page, PageMeta, Paginator, Prepared, RawPage, SetCreated, SetInfo,
};
pub use decode::{Decoded, decode_arrow};
pub use error::{Error, Result};
pub use fields::{Block, BlockField, Log, LogField, Transaction, TransactionField};
pub use query::{Fields, LogFilter, Query, TransactionFilter};
