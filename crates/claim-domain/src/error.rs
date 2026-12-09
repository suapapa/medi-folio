use thiserror::Error;

/// Domain-level validation, parsing, and serialization errors.
#[derive(Debug, Error)]
pub enum DomainError {
    #[error("JSON 파싱 오류: {0}")]
    JsonParse(String),

    #[error("YAML 직렬화/파싱 오류: {0}")]
    Yaml(String),

    #[error("분류 응답 형식 오류: {0}")]
    InvalidClassifyShape(String),

    #[error("추출 응답 형식 오류: {0}")]
    InvalidExtractShape(String),
}
