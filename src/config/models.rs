//! `"models": {"codex": ["gpt-5.5", "gpt-5.5-mini"]}`: the models that the
//! start dialog offers for each harness. A harness the file leaves out
//! offers its built-in list (`Harness::default_models`).

use super::{Config, ConfigError, Harness};
use crate::domain::ModelName;
use std::collections::BTreeMap;

/// harness -> models, as the file lists them. Only harnesses the file names.
pub type Models = BTreeMap<Harness, Vec<ModelName>>;

pub(super) fn parse(file: BTreeMap<Harness, Vec<String>>) -> Result<Models, ConfigError> {
    file.into_iter()
        .map(|(harness, names)| {
            if harness.model_flag().is_none() && !names.is_empty() {
                return Err(ConfigError::NoModelFlag(harness));
            }
            let models = names
                .iter()
                .map(|name| ModelName::parse(name).map_err(|e| ConfigError::BadModel { harness, error: e }))
                .collect::<Result<Vec<_>, _>>()?;
            Ok((harness, models))
        })
        .collect()
}

impl Config {
    /// The models the start dialog offers for `harness`, after `default`.
    pub fn models(&self, harness: Harness) -> Vec<ModelName> {
        match self.models.get(&harness) {
            Some(models) => models.clone(),
            None => harness.default_models().iter().filter_map(|m| ModelName::parse(m).ok()).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn models(text: &str, harness: Harness) -> Result<Vec<String>, ConfigError> {
        let config = super::super::parse(text, Path::new("config.json"))?;
        Ok(config.models(harness).iter().map(|m| m.as_str().to_string()).collect())
    }

    #[test]
    fn each_harness_offers_its_built_in_list_until_the_file_names_one() {
        assert_eq!(models("{}", Harness::Claude).expect("loads"), ["opus", "sonnet", "haiku"]);
        assert!(models("{}", Harness::Codex).expect("loads").is_empty());
        let text = r#"{"models":{"codex":["gpt-5.5"],"claude":["opus[1m]"]}}"#;
        assert_eq!(models(text, Harness::Codex).expect("loads"), ["gpt-5.5"]);
        assert_eq!(models(text, Harness::Claude).expect("loads"), ["opus[1m]"]);
        assert!(models(r#"{"models":{"claude":[]}}"#, Harness::Claude).expect("loads").is_empty());
    }

    #[test]
    fn a_bad_model_list_is_an_error() {
        let err = models(r#"{"models":{"pi":["two words"]}}"#, Harness::Pi).expect_err("bad name");
        assert_eq!(err.to_string(), "invalid config: models.pi: a model name can not have ' '");
        let err = models(r#"{"models":{"opencode":["x"]}}"#, Harness::OpenCode).expect_err("no flag");
        assert_eq!(err.to_string(), "invalid config: models.opencode: opencode takes no --model flag");
        assert!(models(r#"{"models":{"opencode":[]}}"#, Harness::OpenCode).is_ok());
        assert!(matches!(models(r#"{"models":{"gemini":[]}}"#, Harness::Pi), Err(ConfigError::Json { .. })));
        assert!(matches!(models(r#"{"models":["opus"]}"#, Harness::Pi), Err(ConfigError::Json { .. })));
    }
}
