#[derive(Debug, thiserror::Error)]
#[error("Backend operation {operation} failed{table_name:?}: {err}")]
pub(crate) struct BackendErr {
    // One of:
    // CreateNewDatabase,
    // OpenExistingDatabase,
    // OpenOrCreateDatabase,
    // BeginRead,
    // BeginWrite,
    // CloseRead,
    // CommitWrite,
    // AbortWrite,
    // Inventory,
    // OpenTable,
    // CreateTable,
    // Get,
    // Insert,
    // Remove,
    operation: &'static str,
    table_name: Option<String>,
    err: String,
}
