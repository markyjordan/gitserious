//! Release tags: `vX.Y.Z` for a stable release and `vX.Y.Z-rcN` for a candidate.

/// A release tag, its parts kept as written, as the release scripts matched them.
#[derive(Debug, Eq, PartialEq)]
pub struct Tag {
    /// `X.Y.Z`.
    pub version: String,
    /// `X.Y`, the family `release/X.Y` serves.
    pub family: String,
    /// `N` of a candidate's `-rcN`.
    pub candidate: Option<String>,
}

impl Tag {
    /// Reads exactly `vX.Y.Z` or `vX.Y.Z-rcN`, where N does not start with 0.
    pub fn parse(text: &str) -> Option<Self> {
        let rest = text.strip_prefix('v')?;
        let (version, candidate) = match rest.split_once("-rc") {
            Some((version, number)) => (version, Some(number)),
            None => (rest, None),
        };
        let parts: Vec<&str> = version.split('.').collect();
        let digits =
            |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        if parts.len() != 3 || !parts.iter().all(|part| digits(part)) {
            return None;
        }
        if candidate.is_some_and(|number| !digits(number) || number.starts_with('0')) {
            return None;
        }
        Some(Self {
            version: version.to_owned(),
            family: format!("{}.{}", parts[0], parts[1]),
            candidate: candidate.map(str::to_owned),
        })
    }
}

/// Whether `text` is `X.Y`, a release family.
pub fn is_family(text: &str) -> bool {
    text.split_once('.').is_some_and(|(major, minor)| {
        [major, minor]
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_and_candidate_tags_parse_into_their_parts() {
        assert_eq!(
            Tag::parse("v0.1.0"),
            Some(Tag {
                version: "0.1.0".to_owned(),
                family: "0.1".to_owned(),
                candidate: None,
            })
        );
        assert_eq!(
            Tag::parse("v12.30.4-rc10"),
            Some(Tag {
                version: "12.30.4".to_owned(),
                family: "12.30".to_owned(),
                candidate: Some("10".to_owned()),
            })
        );
        assert!(
            Tag::parse("v01.0.0").is_some(),
            "the scripts accepted leading zeros"
        );
    }

    #[test]
    fn anything_else_is_not_a_release_tag() {
        for text in [
            "0.1.0",
            "v0.1",
            "v0.1.0.1",
            "v0.1.0-rc0",
            "v0.1.0-rc",
            "v0.1.0-rc01",
            "v0.1.0-beta1",
            "v0.1.0-rc1x",
            "dry-run",
            "v.1.0",
            "",
            "v0.1.0 ",
        ] {
            assert_eq!(Tag::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_family_is_two_numbers() {
        assert!(is_family("0.1") && is_family("10.20"));
        for text in ["0", "0.1.0", "v0.1", ".1", "0.", "0.x", ""] {
            assert!(!is_family(text), "{text:?}");
        }
    }
}
