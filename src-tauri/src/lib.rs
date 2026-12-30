//! acc-desktop: Tauri IPC and native file dialogs (P1.7 thin slice).

#![forbid(unsafe_code)]

use acc_app as _;
use acc_model as _;

mod ipc;

pub use ipc::{
    DatasetPageInput, Desktop, ImportConfirmInput, ImportProposalsInput, ImportStartInput, PageDto,
    PageReqInput, ProjectCreateInput, ProjectInfo, SheetPreviewInput, SourceDto, TaskStatusInput,
    run,
};
