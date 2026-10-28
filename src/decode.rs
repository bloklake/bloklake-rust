//! Arrow → JSON, exactly like the server's `/query/json`: unsigned integers → numbers,
//! FixedSizeBinary(16) → decimal string, the uint256 columns → decimal string, every other
//! binary value → `0x` hex, lists → arrays, structs → objects, null → null.
use crate::error::{Error, Result};
use crate::fields::is_uint256;
use arrow::array::{Array, ArrayRef, AsArray, RecordBatch};
use arrow::datatypes::{DataType, UInt8Type, UInt16Type, UInt32Type, UInt64Type};
use arrow::ipc::reader::StreamReader;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::io::Cursor;

/// Rows per row type, and the response's `bl.*` metadata.
pub type Decoded = (HashMap<String, Vec<Map<String, Value>>>, HashMap<String, String>);

const HEX: &[u8; 16] = b"0123456789abcdef";

fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(2 + 2 * b.len());
    s.push_str("0x");
    for &x in b {
        s.push(HEX[(x >> 4) as usize] as char);
        s.push(HEX[(x & 15) as usize] as char);
    }
    s
}

/// A big-endian unsigned integer of any width in decimal.
fn decimal(be: &[u8]) -> String {
    if be.len() <= 16 {
        let mut buf = [0u8; 16];
        buf[16 - be.len()..].copy_from_slice(be);
        return u128::from_be_bytes(buf).to_string();
    }
    let mut n = be.to_vec();
    let mut digits = Vec::new();
    while n.iter().any(|&b| b != 0) {
        let mut rem = 0u32;
        for b in n.iter_mut() {
            let cur = (rem << 8) | u32::from(*b);
            *b = (cur / 10) as u8;
            rem = cur % 10;
        }
        digits.push(b'0' + rem as u8);
    }
    if digits.is_empty() {
        return "0".into();
    }
    digits.reverse();
    String::from_utf8(digits).expect("ASCII digits")
}

fn encode(a: &ArrayRef, dt: &DataType, i: usize, uint256: bool) -> Result<Value> {
    if a.is_null(i) {
        return Ok(Value::Null);
    }
    Ok(match dt {
        DataType::UInt8 => a.as_primitive::<UInt8Type>().value(i).into(),
        DataType::UInt16 => a.as_primitive::<UInt16Type>().value(i).into(),
        DataType::UInt32 => a.as_primitive::<UInt32Type>().value(i).into(),
        DataType::UInt64 => a.as_primitive::<UInt64Type>().value(i).into(),
        DataType::FixedSizeBinary(w) => {
            let b = a.as_fixed_size_binary().value(i);
            if *w == 16 || uint256 {
                Value::String(decimal(b))
            } else {
                Value::String(hex(b))
            }
        }
        DataType::Binary => Value::String(hex(a.as_binary::<i32>().value(i))),
        DataType::LargeBinary => Value::String(hex(a.as_binary::<i64>().value(i))),
        DataType::List(f) => {
            let child = a.as_list::<i32>().value(i);
            let items = (0..child.len())
                .map(|j| encode(&child, f.data_type(), j, false))
                .collect::<Result<_>>()?;
            Value::Array(items)
        }
        DataType::Struct(fields) => {
            let s = a.as_struct();
            let mut o = Map::with_capacity(fields.len());
            for (f, c) in fields.iter().zip(s.columns()) {
                o.insert(f.name().clone(), encode(c, f.data_type(), i, false)?);
            }
            Value::Object(o)
        }
        other => {
            return Err(Error::client(
                "decode",
                format!("unsupported Arrow type {other} in response"),
            ));
        }
    })
}

fn batch_rows(batch: &RecordBatch, row_type: &str, out: &mut Vec<Map<String, Value>>) -> Result<()> {
    let schema = batch.schema();
    let wide: Vec<bool> = schema.fields().iter().map(|f| is_uint256(row_type, f.name())).collect();
    for i in 0..batch.num_rows() {
        let mut row = Map::with_capacity(batch.num_columns());
        for ((f, c), &w) in schema.fields().iter().zip(batch.columns()).zip(&wide) {
            row.insert(f.name().clone(), encode(c, f.data_type(), i, w)?);
        }
        out.push(row);
    }
    Ok(())
}

/// Decode a `/query` body: one Arrow IPC stream per row type, back to back. Fails with
/// `truncated` if streams are missing or fewer rows arrived than `bl.objects` announced.
pub fn decode_arrow(body: &[u8]) -> Result<Decoded> {
    let truncated = |e: &dyn std::fmt::Display| Error::client("truncated", format!("response ended early: {e}"));
    let mut cursor = Cursor::new(body);
    let mut rows = HashMap::new();
    let meta = loop {
        // One complete IPC stream; the reader stops at its end-of-stream marker.
        let reader = StreamReader::try_new(&mut cursor, None).map_err(|e| truncated(&e))?;
        let meta = reader.schema().metadata().clone();
        let row_type = meta.get("bl.row_type").cloned().unwrap_or_default();
        let mut out = Vec::new();
        for batch in reader {
            batch_rows(&batch.map_err(|e| truncated(&e))?, &row_type, &mut out)?;
        }
        rows.insert(row_type, out);
        let expected = meta
            .get("bl.streams")
            .map_or(0, |s| s.split(',').filter(|x| !x.is_empty()).count());
        if rows.len() >= expected {
            break meta;
        }
    };
    let received: usize = rows.values().map(Vec::len).sum();
    if meta.get("bl.objects").and_then(|o| o.parse().ok()) != Some(received) {
        return Err(Error::client(
            "truncated",
            format!(
                "got {received} of {} rows",
                meta.get("bl.objects").map_or("?", String::as_str)
            ),
        ));
    }
    Ok((rows, meta))
}
