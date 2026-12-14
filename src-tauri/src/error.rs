use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("The selected folder is unavailable.")]
    Unavailable,
    #[error("The folder path uses characters Folio cannot store.")]
    InvalidPath,
    #[error("This folder is already registered as another library.")]
    FolderInUse,
    #[error("Open a library first.")]
    NoActiveVault,
    #[error("Wait for the current import, or cancel it before opening another library.")]
    ImportBusy,
    #[error("There is no import to retry.")]
    NoImport,
    #[error("Choose at most 64 files or folders at a time.")]
    TooManyInputs,
    #[error("This article is no longer available. Rescan the library to refresh the list.")]
    ArticleUnavailable,
    #[error("This image is missing, unsupported, or too large.")]
    ImageUnavailable,
    #[error("Folio could not save this reading position.")]
    InvalidPosition,
    #[error("Folio could not open this link.")]
    OpenLink,
    #[error("Folio could not copy this code.")]
    Clipboard,
    #[error("{0}")]
    Organization(&'static str),
    #[error("{0}")]
    Search(String),
    #[error("{0}")]
    Maintenance(&'static str),
    #[error("{0}")]
    Annotation(&'static str),
    #[error("Folio could not access its local data.")]
    Storage(#[from] std::io::Error),
    #[error("Folio could not open its local database.")]
    Database(#[from] rusqlite::Error),
    #[error("Folio could not complete the background operation.")]
    Worker,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    code: &'static str,
    message: String,
    retryable: bool,
}

impl From<Error> for CommandError {
    fn from(error: Error) -> Self {
        let storage_full = match &error {
            Error::Storage(error) => error.kind() == std::io::ErrorKind::StorageFull,
            Error::Database(error) => {
                error.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull)
            }
            _ => false,
        };
        if storage_full {
            return Self {
                code: "storage_full",
                message: "The drive is full. Free up space and try again.".to_owned(),
                retryable: true,
            };
        }
        let (code, retryable) = match error {
            Error::Unavailable => ("unavailable", true),
            Error::InvalidPath => ("invalid_path", false),
            Error::FolderInUse => ("folder_in_use", false),
            Error::NoActiveVault => ("no_active_vault", false),
            Error::ImportBusy => ("import_busy", true),
            Error::NoImport => ("no_import", false),
            Error::TooManyInputs => ("too_many_inputs", false),
            Error::ArticleUnavailable => ("article_unavailable", true),
            Error::ImageUnavailable => ("image_unavailable", false),
            Error::InvalidPosition => ("invalid_position", false),
            Error::OpenLink => ("open_link", true),
            Error::Clipboard => ("clipboard", true),
            Error::Organization(_) => ("organization", false),
            Error::Search(_) => ("search", false),
            Error::Annotation(_) => ("annotation", false),
            Error::Maintenance(_) => ("maintenance", true),
            Error::Storage(_) => ("storage", true),
            Error::Database(_) => ("database", true),
            Error::Worker => ("worker", true),
        };
        Self {
            code,
            message: error.to_string(),
            retryable,
        }
    }
}
