use anyhow::Result;
use serde::Serialize;
use std::time::Instant;
use ts_rs::TS;

#[derive(TS, Serialize)]
#[ts(rename_all = "camelCase")]
struct Decision {
    action: String,
    rows_a: Vec<u32>,
    rows_b: Vec<u32>,
    expected_row_hashes: Vec<String>,
    reason: Option<String>,
}

#[derive(TS, Serialize)]
#[ts(rename_all = "camelCase")]
struct Page<T> {
    items: Vec<T>,
    next_cursor: Option<String>,
    total: String,
}

#[derive(Serialize, Clone)]
struct Row {
    source_row: u32,
    seller_tax_id: String,
    series: String,
    invoice_no: String,
    date: i32,
    amount: String,
    description: String,
    c1: String, c2: String, c3: String, c4: String, c5: String,
    c6: String, c7: String, c8: String, c9: String, c10: String,
    c11: String, c12: String, c13: String, c14: String,
}

fn main() -> Result<()> {
    std::env::set_var("TS_RS_EXPORT_DIR", "../../spikes/evidence/generated");
    let dec = Decision {
        action: "confirm".into(),
        rows_a: vec![2], rows_b: vec![2],
        expected_row_hashes: vec!["00".into()], reason: None,
    };
    Decision::export()?;
    Page::<Decision>::export()?;
    let ts = std::fs::read_to_string("../../spikes/evidence/generated/Decision.ts").unwrap_or_default();
    println!("Decision.ts = {:?}", ts.replace('\n', " | "));
    println!("has rowsA={} rowsB={} expectedRowHashes={}", ts.contains("rowsA"), ts.contains("rowsB"), ts.contains("expectedRowHashes"));

    // Paging benchmark: 200k rows x 20 columns, page 200 rows, serialize to JSON.
    let n = 200_000u32;
    let rows: Vec<Row> = (0..n).map(|i| Row {
        source_row: i + 2,
        seller_tax_id: format!("{:010}", 1000000000 + (i % 9000)),
        series: if i % 3 == 0 { "C26TAA".to_string() } else { "C26TAB".to_string() },
        invoice_no: format!("{:08}", i + 1),
        date: 45000 + (i as i32 % 1000),
        amount: format!("{}.25", i * 3),
        description: format!("Hàng hóa đợt {}", i % 500),
        c1: format!("{}", i % 1000), c2: format!("{}", i % 1000), c3: format!("{}", i % 1000),
        c4: format!("{}", i % 1000), c5: format!("{}", i % 1000), c6: format!("{}", i % 1000),
        c7: format!("{}", i % 1000), c8: format!("{}", i % 1000), c9: format!("{}", i % 1000),
        c10: format!("{}", i % 1000), c11: format!("{}", i % 1000), c12: format!("{}", i % 1000),
        c13: format!("{}", i % 1000), c14: format!("{}", i % 1000),
    }).collect();
    let page_size = 200usize;
    let mut worst = 0u128; let mut sum = 0u128; let rounds = 100usize;
    for k in 0..rounds {
        let offset = ((k * 1793) % (n as usize / page_size)) * page_size;
        let t = Instant::now();
        let page = Page { items: rows[offset..offset+page_size].to_vec(), next_cursor: Some(format!("{}", offset + page_size)), total: n.to_string() };
        let body = serde_json::to_string(&page)?;
        let us = t.elapsed().as_micros();
        worst = worst.max(us); sum += us;
        std::hint::black_box(body);
    }
    println!("paging rows={} cols=20 page_size={} avg_us={} worst_us={} under_200ms={}", n, page_size, sum / rounds as u128, worst, worst < 200_000);
    Ok(())
}
