use acc_engine::propose_table;
use acc_model::{RawCell, RawSheet, RawValue, SheetMeta, SheetVisibility};

fn cell(row: u32, col: u16, value: &str) -> RawCell {
    RawCell {
        row,
        col,
        value: RawValue::Text(value.into()),
        formula: None,
        number_format: None,
    }
}

#[test]
fn total_row_detection_rejects_company_name() {
    let sheet = RawSheet {
        meta: SheetMeta {
            name: "S".into(),
            visibility: SheetVisibility::Visible,
            hidden_rows: Vec::new(),
            hidden_cols: Vec::new(),
            merged: Vec::new(),
        },
        cells: vec![
            cell(0, 0, "Tên"),
            cell(0, 1, "Số tiền"),
            cell(1, 0, "Tổng công ty ABC"),
            cell(1, 1, "100"),
            cell(2, 0, "Tổng cộng"),
            cell(2, 1, "100"),
        ],
    };
    let proposal = propose_table(&sheet);
    assert_eq!(proposal.header_row, Some(0));
    assert_eq!(proposal.total_rows, vec![2]);
}
