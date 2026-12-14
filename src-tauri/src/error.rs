use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("The selected folder is unavailable.")]
    Unavailable,
    #[error("The folder path uses characters Folio cannot store.")]
    InvalidPath,
    #[error("This folder is already registered as another library.")]
    FolderInUse,
    #[error("There is no library to reconnect.")]
    NoActiveVault,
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
        let (code, retryable) = match error {
            Error::Unavailable => ("unavailable", true),
            Error::InvalidPath => ("invalid_path", false),
            Error::FolderInUse => ("folder_in_use", false),
            Error::NoActiveVault => ("no_active_vault", false),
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
