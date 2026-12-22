use serde::Serialize;

/// Name-value variable entry emitted inside [`crate::report::ReportEvent::Locals`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReportVariable {
    pub name: String,
    pub value: String,
}
