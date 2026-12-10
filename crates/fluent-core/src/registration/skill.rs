//! The consumption skill of a registration: the skill layer of its registry
//! artifact, or the `SKILL.md` of a local bundle.

use schemars::JsonSchema;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

/// Frontmatter keys Fluent v0.1 skills carried and that are now rejected:
/// the artifact binds the skill to its protocol and TII, and Fluent states
/// the network.
pub const REMOVED_KEYS: [&str; 3] = ["protocol", "tii_digest", "network"];

/// A consumption skill: YAML frontmatter followed by a Markdown body.
///
/// A skill holds for every deployment of its protocol version: it names no
/// network. Unknown frontmatter keys are errors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillDocument {
    /// The skill name.
    pub name: String,
    /// One sentence saying what the skill covers and when to use it.
    pub description: String,
    /// The skill's license, for example `Apache-2.0`.
    pub license: Option<String>,
    /// The skill's own revision, starting at 1.
    pub revision: u32,
    /// What the assistant must obtain outside Fluent.
    pub dependencies: Vec<SkillDependency>,
    /// The Markdown after the frontmatter, byte for byte.
    pub body: String,
}

/// Something a skill needs from outside Fluent, and the transactions that need
/// it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkillDependency {
    /// Stable identifier of the dependency.
    pub id: String,
    /// What the dependency is and how to obtain it.
    pub description: String,
    /// Names of the transactions that need it.
    pub required_for: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frontmatter {
    name: String,
    description: String,
    #[serde(default)]
    license: Option<String>,
    revision: u32,
    #[serde(default)]
    dependencies: Vec<SkillDependency>,
    // Accepted only to be rejected by name; see `REMOVED_KEYS`.
    #[serde(default)]
    protocol: Option<IgnoredAny>,
    #[serde(default)]
    tii_digest: Option<IgnoredAny>,
    #[serde(default)]
    network: Option<IgnoredAny>,
}

impl SkillDocument {
    /// Parses a skill: a `---` line, YAML frontmatter, a closing `---` line,
    /// then the Markdown body, which is kept verbatim.
    pub fn parse(text: &str) -> Result<SkillDocument, String> {
        let (yaml, body) = split_frontmatter(text).ok_or_else(|| {
            "must start with YAML frontmatter between two `---` lines".to_string()
        })?;
        let front: Frontmatter = serde_saphyr::from_str(yaml).map_err(|err| {
            let message = err.without_snippet().to_string();
            format!("invalid frontmatter: {}", one_line(&message))
        })?;

        let mut problems = Vec::new();
        for (key, present) in REMOVED_KEYS.into_iter().zip([
            front.protocol.is_some(),
            front.tii_digest.is_some(),
            front.network.is_some(),
        ]) {
            if present {
                problems.push(format!(
                    "frontmatter `{key}` was removed: the artifact binds the skill to its \
                     protocol and TII, and Fluent states the network"
                ));
            }
        }
        if !is_skill_name(&front.name) {
            problems.push(format!(
                "frontmatter `name` `{}` must match ^[a-z][a-z0-9-]{{1,63}}$",
                front.name
            ));
        }
        for (key, value) in [("name", &front.name), ("description", &front.description)] {
            if value.trim().is_empty() {
                problems.push(format!("frontmatter `{key}` must not be empty"));
            }
        }
        if front.revision == 0 {
            problems.push("frontmatter `revision` starts at 1".to_string());
        }
        if !problems.is_empty() {
            return Err(problems.join("; "));
        }

        Ok(SkillDocument {
            name: front.name,
            description: front.description,
            license: front.license,
            revision: front.revision,
            dependencies: front.dependencies,
            body: body.to_string(),
        })
    }
}

/// Whether `name` matches `^[a-z][a-z0-9-]{1,63}$`.
fn is_skill_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && (2..=64).contains(&name.len())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Splits `text` into its frontmatter and body, or `None` when it has no
/// frontmatter.
///
/// The frontmatter keeps its opening `---`, a YAML document marker, so parser
/// line numbers match the file.
fn split_frontmatter(text: &str) -> Option<(&str, &str)> {
    let opening = ["---\n", "---\r\n"]
        .into_iter()
        .find(|marker| text.starts_with(marker))?;
    let mut offset = opening.len();
    for line in text[offset..].split_inclusive('\n') {
        if line.trim_end_matches(['\n', '\r']) == "---" {
            return Some((&text[..offset], &text[offset + line.len()..]));
        }
        offset += line.len();
    }
    None
}

/// Collapses a possibly multi-line parser message onto one line.
fn one_line(message: &str) -> String {
    message.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKILL: &str = "---\n\
        name: transfer\n\
        description: Move ADA between two addresses. Use when the user asks to send ADA.\n\
        license: Apache-2.0\n\
        revision: 2\n\
        dependencies:\n\
        \x20 - id: sender_address\n\
        \x20   description: The user's bech32 address.\n\
        \x20   required_for: [transfer]\n\
        ---\n\
        # Transfer\n\
        \n\
        Body with --- inside a line.\n";

    #[test]
    fn parses_frontmatter_and_keeps_the_body_verbatim() {
        let skill = SkillDocument::parse(SKILL).unwrap();
        assert_eq!(skill.name, "transfer");
        assert_eq!(skill.license.as_deref(), Some("Apache-2.0"));
        assert_eq!(skill.revision, 2);
        assert_eq!(
            skill.dependencies,
            [SkillDependency {
                id: "sender_address".into(),
                description: "The user's bech32 address.".into(),
                required_for: vec!["transfer".into()],
            }]
        );
        assert_eq!(skill.body, "# Transfer\n\nBody with --- inside a line.\n");
    }

    #[test]
    fn dependencies_and_license_are_optional() {
        let text = SKILL
            .replace("license: Apache-2.0\n", "")
            .replace(
                "dependencies:\n  - id: sender_address\n    description: The user's bech32 address.\n    required_for: [transfer]\n",
                "",
            );
        let skill = SkillDocument::parse(&text).unwrap();
        assert_eq!(skill.license, None);
        assert!(skill.dependencies.is_empty());
    }

    #[test]
    fn accepts_crlf_and_an_empty_body() {
        let skill = SkillDocument::parse(&SKILL.replace('\n', "\r\n")).unwrap();
        assert_eq!(
            skill.body,
            "# Transfer\r\n\r\nBody with --- inside a line.\r\n"
        );
        let head = &SKILL[..SKILL.find("# Transfer").unwrap()];
        assert_eq!(SkillDocument::parse(head).unwrap().body, "");
        let unterminated = head.trim_end_matches('\n');
        assert_eq!(SkillDocument::parse(unterminated).unwrap().body, "");
    }

    #[test]
    fn requires_frontmatter() {
        for text in ["# Transfer\n", "", "---\nname: x\n", " ---\nname: x\n---\n"] {
            let err = SkillDocument::parse(text).unwrap_err();
            assert!(err.contains("must start with YAML frontmatter"), "{err}");
        }
    }

    #[test]
    fn errors_report_the_line_in_the_file() {
        let err = SkillDocument::parse(&SKILL.replace("revision: 2", "revision: two")).unwrap_err();
        assert!(err.ends_with("invalid u32 at line 5, column 11"), "{err}");
    }

    #[test]
    fn rejects_missing_unknown_and_invalid_fields() {
        for (edit, expected) in [
            (SKILL.replace("revision: 2\n", ""), "revision"),
            (SKILL.replace("revision: 2", "revision: two"), "invalid u32"),
            (SKILL.replace("license:", "licence:"), "licence"),
            (
                SKILL.replace("    required_for: [transfer]\n", ""),
                "required_for",
            ),
        ] {
            let err = SkillDocument::parse(&edit).unwrap_err();
            assert!(err.starts_with("invalid frontmatter: "), "{err}");
            assert!(!err.contains("-->"), "snippet in {err}");
            assert!(err.contains(expected), "{expected}: {err}");
            assert!(!err.contains('\n'), "{err}");
        }
        for (edit, expected) in [
            (
                SKILL.replace("revision: 2", "revision: 0"),
                "frontmatter `revision` starts at 1",
            ),
            (
                SKILL.replace("name: transfer", "name: Transfer_1"),
                "frontmatter `name` `Transfer_1` must match ^[a-z][a-z0-9-]{1,63}$",
            ),
            (
                SKILL.replace(
                    "description: Move ADA between two addresses. Use when the user asks to send ADA.",
                    "description: \"\"",
                ),
                "frontmatter `description` must not be empty",
            ),
        ] {
            let err = SkillDocument::parse(&edit).unwrap_err();
            assert!(err.starts_with(expected), "{expected}: {err}");
        }
    }

    #[test]
    fn rejects_the_removed_binding_keys_by_name() {
        for (line, key) in [
            ("protocol: acme/transfer:0.1.0\n", "protocol"),
            ("tii_digest: sha256:00\n", "tii_digest"),
            ("network: preprod\n", "network"),
        ] {
            let text = SKILL.replace("revision: 2\n", &format!("revision: 2\n{line}"));
            let err = SkillDocument::parse(&text).unwrap_err();
            assert_eq!(
                err,
                format!(
                    "frontmatter `{key}` was removed: the artifact binds the skill to its \
                     protocol and TII, and Fluent states the network"
                )
            );
        }
    }

    #[test]
    fn skill_names_follow_the_contract() {
        for name in ["transfer", "strike-staking", "a1"] {
            assert!(is_skill_name(name), "{name}");
        }
        for name in ["", "a", "1abc", "-abc", "Abc", "a_b", &"a".repeat(65)] {
            assert!(!is_skill_name(name), "{name}");
        }
    }
}
