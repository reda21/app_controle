use std::fmt;

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug)]
pub enum AppError {
    Io {
        context: &'static str,
        source: std::io::Error,
    },
    Serialization(serde_json::Error),
    Excel(rust_xlsxwriter::XlsxError),
    BrowserNotFound,
    PdfGenerationFailed,
}

impl AppError {
    pub fn io(context: &'static str, source: std::io::Error) -> Self {
        Self::Io { context, source }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { context, source } => write!(f, "{context} : {source}"),
            Self::Serialization(err) => write!(f, "Erreur de sérialisation JSON : {err}"),
            Self::Excel(err) => write!(f, "Erreur Excel : {err}"),
            Self::BrowserNotFound => write!(
                f,
                "Microsoft Edge ou Google Chrome est introuvable pour générer le PDF."
            ),
            Self::PdfGenerationFailed => write!(
                f,
                "La génération du PDF a échoué. Vérifiez que le fichier cible n'est pas ouvert dans un autre lecteur."
            ),
        }
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Serialization(err) => Some(err),
            Self::Excel(err) => Some(err),
            Self::BrowserNotFound | Self::PdfGenerationFailed => None,
        }
    }
}

impl From<serde_json::Error> for AppError {
    fn from(value: serde_json::Error) -> Self {
        Self::Serialization(value)
    }
}

impl From<rust_xlsxwriter::XlsxError> for AppError {
    fn from(value: rust_xlsxwriter::XlsxError) -> Self {
        Self::Excel(value)
    }
}
