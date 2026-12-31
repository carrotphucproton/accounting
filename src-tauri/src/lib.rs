//! acc-desktop: Tauri IPC and native file dialogs (P1.7 thin slice).

#![forbid(unsafe_code)]

use acc_app as _;
use acc_model as _;

mod ipc;

pub use ipc::{
    AuditPageInput, BackupDto, DatasetIdInput, DatasetPageInput, DatasetSummaryDto, DecisionInput,
    DecisionSeqDto, Desktop, DestinationTicketDto, ExportManifestDto, ExportPlanDto,
    ExportPlanInput, ExportStartInput, FileTicket, ImportConfirmInput, ImportProposalsInput,
    ImportStartInput, IpcError, PageDto, PageReqInput, ProjectCreateInput, ProjectInfo,
    ProjectListItemDto, ProjectRestoreInput, ReconConfigInput, ReconDecideInput, ReconPageInput,
    ReconRowDto, ReconRunInput, ReconStartDto, ReconStartInput, ReconSummaryDto, ReconValueDto,
    SheetPreviewInput, SourceDto, TaskStatusInput, run,
};
