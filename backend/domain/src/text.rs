use crate::error::EntityKind;
use crate::DomainError;
use serde::{Deserialize, Serialize};
use std::fmt;

pub struct Trimmed(pub String);

impl Trimmed {
    pub fn is_empty(&self) -> bool {
        self.0.trim().is_empty()
    }

    pub fn as_str(&self) -> &str {
        self.0.trim()
    }

    pub fn into_string(self) -> String {
        let trimmed = self.0.trim();
        if trimmed.len() == self.0.len() {
            self.0
        } else {
            trimmed.to_owned()
        }
    }

    pub fn into_original(self) -> String {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Title(String);

impl Title {
    pub fn parse(value: Trimmed, entity: EntityKind) -> Result<Self, DomainError> {
        if value.is_empty() {
            return Err(DomainError::EmptyTitle { entity });
        }
        Ok(Self(value.into_string()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for Title {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SanitizedText(String);

impl SanitizedText {
    pub fn parse(value: Trimmed) -> Option<Self> {
        if value.is_empty() {
            None
        } else {
            Some(Self(value.into_string()))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for SanitizedText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trimmed_reuses_original_when_no_whitespace() {
        let original = "hello".to_owned();
        let ptr = original.as_ptr();
        let result = Trimmed(original).into_string();
        assert_eq!(result.as_ptr(), ptr);
        assert_eq!(result, "hello");
    }

    #[test]
    fn trimmed_allocates_new_string_when_whitespace() {
        let result = Trimmed(" hello ".to_owned()).into_string();
        assert_eq!(result, "hello");
    }

    #[test]
    fn trimmed_is_empty_for_blank() {
        assert!(Trimmed("".to_owned()).is_empty());
        assert!(Trimmed("   ".to_owned()).is_empty());
        assert!(!Trimmed("a".to_owned()).is_empty());
    }

    #[test]
    fn title_rejects_empty_and_trims() {
        assert!(Title::parse(Trimmed("".into()), EntityKind::OrdinaryEvent).is_err());
        assert!(Title::parse(Trimmed("   ".into()), EntityKind::OrdinaryEvent).is_err());
        assert_eq!(
            Title::parse(Trimmed(" hello ".into()), EntityKind::OrdinaryEvent)
                .unwrap()
                .as_str(),
            "hello"
        );
    }

    #[test]
    fn sanitized_text_returns_none_for_blank() {
        assert!(SanitizedText::parse(Trimmed("".into())).is_none());
        assert!(SanitizedText::parse(Trimmed("   ".into())).is_none());
        assert_eq!(
            SanitizedText::parse(Trimmed(" hello ".into()))
                .unwrap()
                .as_str(),
            "hello"
        );
    }
}
