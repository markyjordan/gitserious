use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};

use crate::{PropertyDefinition, PropertyKey, PropertyRequirement, PropertyValue};

/// One durable-property response supplied to taxonomy-driven validation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PropertyResponse {
    key: PropertyKey,
    value: Option<PropertyValue>,
}

impl PropertyResponse {
    /// Creates a response. Schema requirements are reported by validation.
    #[must_use]
    pub const fn new(key: PropertyKey, value: Option<PropertyValue>) -> Self {
        Self { key, value }
    }

    /// Returns the durable-property key.
    #[must_use]
    pub const fn key(&self) -> &PropertyKey {
        &self.key
    }

    /// Returns the authored value, when present.
    #[must_use]
    pub const fn value(&self) -> Option<&PropertyValue> {
        self.value.as_ref()
    }
}

/// Whether a property-validation issue blocks acceptance.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValidationSeverity {
    /// The response cannot be accepted.
    Error,
    /// The response is valid but omits recommended durable context.
    Warning,
}

/// One taxonomy-derived property validation outcome.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PropertyValidationIssue {
    severity: ValidationSeverity,
    kind: PropertyValidationIssueKind,
}

impl PropertyValidationIssue {
    /// Returns whether this issue blocks acceptance.
    #[must_use]
    pub const fn severity(&self) -> ValidationSeverity {
        self.severity
    }

    /// Returns the precise validation rule that produced the issue.
    #[must_use]
    pub const fn kind(&self) -> &PropertyValidationIssueKind {
        &self.kind
    }
}

/// A precise property response violation or recommendation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PropertyValidationIssueKind {
    /// A response names a property outside the resolved typeset.
    UnknownProperty(PropertyKey),
    /// More than one response uses the same key.
    DuplicateProperty(PropertyKey),
    /// A required value is absent.
    MissingRequired(PropertyKey),
    /// A recommended value is absent.
    MissingRecommended(PropertyKey),
}

/// All ordered issues derived from validating property responses.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PropertyValidationReport {
    issues: Vec<PropertyValidationIssue>,
}

impl PropertyValidationReport {
    /// Returns issues in deterministic validation order.
    #[must_use]
    pub fn issues(&self) -> &[PropertyValidationIssue] {
        &self.issues
    }
}

pub(crate) fn validate_property_definitions(
    properties: &[PropertyDefinition],
    responses: &[PropertyResponse],
) -> PropertyValidationReport {
    let mut issues = Vec::new();
    let mut seen = BTreeSet::new();
    for response in responses {
        if !seen.insert(response.key()) {
            error(
                &mut issues,
                PropertyValidationIssueKind::DuplicateProperty(response.key().clone()),
            );
            continue;
        }
        if !properties
            .iter()
            .any(|property| property.key() == response.key())
        {
            error(
                &mut issues,
                PropertyValidationIssueKind::UnknownProperty(response.key().clone()),
            );
        }
    }

    for property in properties {
        let response = responses
            .iter()
            .find(|response| response.key() == property.key());
        let has_value = response.is_some_and(|response| response.value().is_some());
        match property.requirement() {
            PropertyRequirement::Required if !has_value => error(
                &mut issues,
                PropertyValidationIssueKind::MissingRequired(property.key().clone()),
            ),
            PropertyRequirement::Recommended if !has_value => {
                issues.push(PropertyValidationIssue {
                    severity: ValidationSeverity::Warning,
                    kind: PropertyValidationIssueKind::MissingRecommended(property.key().clone()),
                });
            }
            PropertyRequirement::Required
            | PropertyRequirement::Recommended
            | PropertyRequirement::Optional
            | PropertyRequirement::Conditional(_) => {}
        }
    }

    PropertyValidationReport { issues }
}

fn error(issues: &mut Vec<PropertyValidationIssue>, kind: PropertyValidationIssueKind) {
    issues.push(PropertyValidationIssue {
        severity: ValidationSeverity::Error,
        kind,
    });
}

impl Display for PropertyValidationIssueKind {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownProperty(key) => write!(
                formatter,
                "property \"{key}\" is not defined for the selected type"
            ),
            Self::DuplicateProperty(key) => {
                write!(formatter, "property \"{key}\" has more than one response")
            }
            Self::MissingRequired(key) => write!(formatter, "complete required property \"{key}\""),
            Self::MissingRecommended(key) => write!(
                formatter,
                "consider completing recommended property \"{key}\""
            ),
        }
    }
}
