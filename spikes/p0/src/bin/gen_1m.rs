use anyhow::Result;
use rust_xlsxwriter::{Workbook, Format};

fn main() -> Result<()> {
    let path = std::env::args().nth(1).unwrap_or_else(|| "large_1m.xlsx".into());
    let rows: u32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1_000_000);
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet_with_constant_memory();
    let headers = ["MST người bán","Ký hiệu","Số hóa đơn","Ngày","Thành tiền","Diễn giải","C1","C2","C3","C4","C5","C6","C7","C8","C9","C10","C11","C12","C13","C14"];
    for (i,h) in headers.iter().enumerate() { ws.write_string(0, i as u16, *h)?; }
    let date_fmt = Format::new().set_num_format("dd/mm/yyyy");
    for r in 1..=rows {
        ws.write_string(r, 0, format!("{:010}", 1000000000 + (r % 9000)))?;
        ws.write_string(r, 1, if r % 3 == 0 { "C26TAA" } else { "C26TAB" })?;
        ws.write_string(r, 2, format!("{:08}", r))?;
        ws.write_number_with_format(r, 3, 45000.0 + (r % 1000) as f64, &date_fmt)?;
        ws.write_number(r, 4, (r as f64) * 1.25 + 0.5)?;
        ws.write_string(r, 5, format!("Hàng hóa đợt {}", r % 500))?;
        for c in 6..20 { ws.write_number(r, c, ((r as u64 + c as u64) % 1000) as f64)?; }
    }
    wb.save(&path)?;
    println!("wrote {path} rows={rows}");
    Ok(())
}
