use acc_app::install_redacted_panic_hook;

fn main() {
    install_redacted_panic_hook();
    panic!("SECRET_CELL_VALUE_9f2 MARKER_HEADER_7a1 /home/secret/full/path.xlsx");
}
