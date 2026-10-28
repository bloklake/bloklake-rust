//! Arrow → JSON conformance: decoding a recorded /query response must give exactly what the
//! server's /query/json returned for the same request (recorded alongside it).
use bloklake::{RawPage, decode_arrow};
use serde_json::Value;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn json(name: &str) -> Value {
    serde_json::from_slice(&fixture(name)).unwrap()
}

#[test]
fn rows_equal_server_json() {
    for name in [
        "eth-all-fields",
        "rh-all-fields",
        "eth-logs-only",
        "eth-empty",
        "synthetic-u256",
    ] {
        let (rows, meta) = decode_arrow(&fixture(&format!("{name}.arrows"))).unwrap();
        let expected = json(&format!("{name}.json"));
        for rt in ["transactions", "logs", "blocks"] {
            let got = rows
                .get(rt)
                .map(|r| Value::Array(r.iter().cloned().map(Value::Object).collect()));
            assert_eq!(got.as_ref(), expected.get(rt), "{name} {rt}");
        }
        assert_eq!(meta["bl.objects"], expected["objects"].to_string(), "{name}");
        assert_eq!(meta["bl.next_block"], expected["next_block"].to_string(), "{name}");
    }
}

#[test]
fn typed_rows_hold_every_field() {
    for name in ["eth-all-fields", "rh-all-fields", "synthetic-u256"] {
        let (mut rows, _) = decode_arrow(&fixture(&format!("{name}.arrows"))).unwrap();
        let raw = RawPage {
            logs: rows.remove("logs").unwrap_or_default(),
            transactions: rows.remove("transactions").unwrap_or_default(),
            blocks: rows.remove("blocks").unwrap_or_default(),
            meta: None,
        };
        let typed = raw.clone().typed().unwrap();
        // typed → JSON drops nulls; every non-null value must survive unchanged
        let back = serde_json::to_value(&typed.transactions).unwrap();
        for (t, r) in back.as_array().unwrap().iter().zip(&raw.transactions) {
            for (k, v) in r {
                if !v.is_null() {
                    assert_eq!(&t[k], v, "{name} {k}");
                }
            }
        }
    }
    let (rows, _) = decode_arrow(&fixture("eth-all-fields.arrows")).unwrap();
    let page = RawPage {
        blocks: rows["blocks"].clone(),
        transactions: rows["transactions"].clone(),
        ..Default::default()
    }
    .typed()
    .unwrap();
    assert!(page.blocks[0].withdrawals.as_ref().unwrap()[0].amount > 0);
    let blob = page.transactions.iter().find(|t| t.r#type == Some(3)).unwrap();
    assert!(blob.blob_versioned_hashes.as_ref().unwrap()[0].starts_with("0x"));
}

#[test]
fn uint256_decimal_and_nested_hex() {
    let (rows, _) = decode_arrow(&fixture("synthetic-u256.arrows")).unwrap();
    let t = &rows["transactions"];
    assert_eq!(
        t[0]["max_refund"],
        "115792089237316195423570985008687907853269984665640564039457584007913129639935"
    );
    assert_eq!(
        t[1]["deposit_value"],
        "1606938044258990275541962092341162602522202993782792835301376"
    );
    assert_eq!(t[2]["deposit_value"], "0");
    assert_eq!(
        t[0]["authorization_list"][0]["chain_id"],
        format!("0x{}01", "00".repeat(31))
    );
}

#[test]
fn truncated_bodies_are_errors() {
    let b = fixture("eth-all-fields.arrows");
    assert_eq!(decode_arrow(&b[..b.len() / 2]).unwrap_err().code, "truncated");
    let e = decode_arrow(&fixture("synthetic-short.arrows")).unwrap_err();
    assert_eq!(e.code, "truncated");
    assert!(e.message.contains("3 of 5"), "{e}");
}
