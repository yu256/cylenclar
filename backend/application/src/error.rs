use cylenclar_domain::DomainError;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryError {
    message: String,
}

impl RepositoryError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for RepositoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RepositoryError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplicationError {
    Conflict,
    Corrupt,
    OutcomeUnknown,
    Validation { path: String, code: &'static str },
    Domain(DomainError),
    InvalidInput { message: &'static str },
    Repository(String),
    NotFound { entity: &'static str },
}

impl ApplicationError {
    pub fn invalid_input(message: &'static str) -> Self {
        Self::InvalidInput { message }
    }

    pub fn not_found(entity: &'static str) -> Self {
        Self::NotFound { entity }
    }
}

impl From<DomainError> for ApplicationError {
    fn from(value: DomainError) -> Self {
        Self::Domain(value)
    }
}

impl From<RepositoryError> for ApplicationError {
    fn from(value: RepositoryError) -> Self {
        Self::Repository(value.to_string())
    }
}

impl fmt::Display for ApplicationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict => f.write_str("conflict"),
            Self::Corrupt => f.write_str("invalid stored contract"),
            Self::OutcomeUnknown => f.write_str("outcome_unknown"),
            Self::Validation { path, code } => write!(f, "{path}: {code}"),
            Self::Domain(error) => error.fmt(f),
            Self::InvalidInput { message } => f.write_str(message),
            Self::Repository(message) => f.write_str(message),
            Self::NotFound { entity } => write!(f, "{entity} was not found"),
        }
    }
}

impl std::error::Error for ApplicationError {}
