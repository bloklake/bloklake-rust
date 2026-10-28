//! Typed queries. See <https://docs.bloklake.com/querying/request-body>.
use crate::fields::{BlockField, LogField, TransactionField};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};

/// Matches logs: every field set must match (AND); a row matches if any filter does (OR).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogFilter {
    /// Contracts that emitted the log (20-byte hex).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<Vec<String>>,
    /// Event selectors (32-byte hex).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic0: Option<Vec<String>>,
    /// Indexed arguments (32-byte hex; addresses left-padded with zeros).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic1: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic2: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic3: Option<Vec<String>>,
    /// Server-side sets (see `Client::create_set`), combined with the literal list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address_set: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic0_set: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic1_set: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic2_set: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic3_set: Option<String>,
}

fn strings<I: IntoIterator<Item = S>, S: Into<String>>(v: I) -> Option<Vec<String>> {
    Some(v.into_iter().map(Into::into).collect())
}

impl LogFilter {
    /// A filter matching every log (narrow it with the methods below).
    pub fn new() -> Self {
        Self::default()
    }
    pub fn address<I: IntoIterator<Item = S>, S: Into<String>>(mut self, v: I) -> Self {
        self.address = strings(v);
        self
    }
    pub fn topic0<I: IntoIterator<Item = S>, S: Into<String>>(mut self, v: I) -> Self {
        self.topic0 = strings(v);
        self
    }
    pub fn topic1<I: IntoIterator<Item = S>, S: Into<String>>(mut self, v: I) -> Self {
        self.topic1 = strings(v);
        self
    }
    pub fn topic2<I: IntoIterator<Item = S>, S: Into<String>>(mut self, v: I) -> Self {
        self.topic2 = strings(v);
        self
    }
    pub fn topic3<I: IntoIterator<Item = S>, S: Into<String>>(mut self, v: I) -> Self {
        self.topic3 = strings(v);
        self
    }
    pub fn address_set(mut self, set_id: impl Into<String>) -> Self {
        self.address_set = Some(set_id.into());
        self
    }
    pub fn topic0_set(mut self, set_id: impl Into<String>) -> Self {
        self.topic0_set = Some(set_id.into());
        self
    }
    pub fn topic1_set(mut self, set_id: impl Into<String>) -> Self {
        self.topic1_set = Some(set_id.into());
        self
    }
    pub fn topic2_set(mut self, set_id: impl Into<String>) -> Self {
        self.topic2_set = Some(set_id.into());
        self
    }
    pub fn topic3_set(mut self, set_id: impl Into<String>) -> Self {
        self.topic3_set = Some(set_id.into());
        self
    }
}

/// Matches transactions: every field set must match (AND); a row matches if any filter does (OR).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionFilter {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<Vec<String>>,
    /// Function selectors: the first 4 bytes of `input`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sighash: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_set: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_set: Option<String>,
    /// Keep only succeeded (`Some(true)`) or reverted (`Some(false)`) transactions.
    #[serde(skip_serializing_if = "Option::is_none", with = "status_bit")]
    pub status: Option<bool>,
    /// Transaction types: 0 legacy, 1 access list, 2 EIP-1559, 3 blob, 4 EIP-7702, and
    /// chain-specific types (Arbitrum 100–120).
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub types: Option<Vec<u8>>,
}

mod status_bit {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &Option<bool>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(b) => s.serialize_u8(u8::from(*b)),
            None => s.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
        Ok(Option::<u8>::deserialize(d)?.map(|b| b == 1))
    }
}

impl TransactionFilter {
    /// A filter matching every transaction (narrow it with the methods below).
    pub fn new() -> Self {
        Self::default()
    }
    pub fn from<I: IntoIterator<Item = S>, S: Into<String>>(mut self, v: I) -> Self {
        self.from = strings(v);
        self
    }
    pub fn to<I: IntoIterator<Item = S>, S: Into<String>>(mut self, v: I) -> Self {
        self.to = strings(v);
        self
    }
    pub fn sighash<I: IntoIterator<Item = S>, S: Into<String>>(mut self, v: I) -> Self {
        self.sighash = strings(v);
        self
    }
    pub fn from_set(mut self, set_id: impl Into<String>) -> Self {
        self.from_set = Some(set_id.into());
        self
    }
    pub fn to_set(mut self, set_id: impl Into<String>) -> Self {
        self.to_set = Some(set_id.into());
        self
    }
    /// `true`: only succeeded transactions; `false`: only reverted ones.
    pub fn status(mut self, succeeded: bool) -> Self {
        self.status = Some(succeeded);
        self
    }
    /// Only transactions of these types (e.g. `[3]` for blob transactions).
    pub fn types(mut self, types: impl IntoIterator<Item = u8>) -> Self {
        self.types = Some(types.into_iter().collect());
        self
    }
}

/// Which columns to return.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fields {
    pub log: Vec<LogField>,
    pub transaction: Vec<TransactionField>,
    pub block: Vec<BlockField>,
}

impl Serialize for Fields {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        struct Names<'a>(Vec<&'a str>);
        impl Serialize for Names<'_> {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                let mut m = s.serialize_map(Some(self.0.len()))?;
                for n in &self.0 {
                    m.serialize_entry(n, &true)?;
                }
                m.end()
            }
        }
        let mut m = s.serialize_map(None)?;
        if !self.log.is_empty() {
            m.serialize_entry("log", &Names(self.log.iter().map(|f| f.as_str()).collect()))?;
        }
        if !self.transaction.is_empty() {
            m.serialize_entry(
                "transaction",
                &Names(self.transaction.iter().map(|f| f.as_str()).collect()),
            )?;
        }
        if !self.block.is_empty() {
            m.serialize_entry("block", &Names(self.block.iter().map(|f| f.as_str()).collect()))?;
        }
        m.end()
    }
}

/// A query.
///
/// ```
/// use bloklake::{Query, LogFilter, LogField};
/// let q = Query::new()
///     .from_block(19_426_000)
///     .to_block(19_427_499)
///     .log(LogFilter::new()
///         .address(["0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48"])
///         .topic0(["0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef"]))
///     .log_fields([LogField::BlockNumber, LogField::Topic1, LogField::Topic2, LogField::Data]);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_block: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_block: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_objects: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub logs: Vec<LogFilter>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub transactions: Vec<TransactionFilter>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub join_transactions: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_interval: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_offset: Option<u64>,
    /// Reject (400) a selected field this chain doesn't have, instead of an all-null column.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub strict_fields: bool,
    pub fields: Fields,
}

impl Query {
    pub fn new() -> Self {
        Self::default()
    }
    /// First block, inclusive (default 0).
    pub fn from_block(mut self, b: u64) -> Self {
        self.from_block = Some(b);
        self
    }
    /// Last block, inclusive (default and maximum: the chain head).
    pub fn to_block(mut self, b: u64) -> Self {
        self.to_block = Some(b);
        self
    }
    /// Target rows per page (default and maximum 100,000). A page never splits a block.
    pub fn max_objects(mut self, n: u64) -> Self {
        self.max_objects = Some(n);
        self
    }
    /// Add a log filter (filters are ORed).
    pub fn log(mut self, f: LogFilter) -> Self {
        self.logs.push(f);
        self
    }
    /// Add a transaction filter (filters are ORed).
    pub fn transaction(mut self, f: TransactionFilter) -> Self {
        self.transactions.push(f);
        self
    }
    /// Also return the transaction of every matched log.
    pub fn join_transactions(mut self) -> Self {
        self.join_transactions = true;
        self
    }
    /// Keep every `interval`-th block (number ≡ `offset` mod `interval`) in the blocks stream.
    pub fn block_interval(mut self, interval: u64, offset: u64) -> Self {
        self.block_interval = Some(interval);
        self.block_offset = Some(offset);
        self
    }
    /// Reject (400) a selected field this chain doesn't have, instead of returning it as an
    /// all-null column listed in `unavailable_fields`.
    pub fn strict_fields(mut self) -> Self {
        self.strict_fields = true;
        self
    }
    pub fn log_fields(mut self, f: impl IntoIterator<Item = LogField>) -> Self {
        self.fields.log.extend(f);
        self
    }
    pub fn transaction_fields(mut self, f: impl IntoIterator<Item = TransactionField>) -> Self {
        self.fields.transaction.extend(f);
        self
    }
    pub fn block_fields(mut self, f: impl IntoIterator<Item = BlockField>) -> Self {
        self.fields.block.extend(f);
        self
    }
}
