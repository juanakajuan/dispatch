/// A model the agent runs, as its `--model` flag takes it: `opus`,
/// `gpt-5.5`, `anthropic/claude-opus-5-5`, or `sonnet[1m]`. It is one argv
/// word and one `git config` value, so it has no whitespace or control
/// character, and it can not start with `-`, where the agent would read it
/// as an option.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModelName(String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelNameError {
    Empty,
    BadChar(char),
    LeadingDash,
}

impl std::fmt::Display for ModelNameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ModelNameError::Empty => f.write_str("a model name is empty"),
            ModelNameError::BadChar(c) => write!(f, "a model name can not have {c:?}"),
            ModelNameError::LeadingDash => f.write_str("a model name can not start with \"-\""),
        }
    }
}

impl ModelName {
    pub fn parse(raw: &str) -> Result<ModelName, ModelNameError> {
        let name = raw.trim();
        if name.is_empty() {
            return Err(ModelNameError::Empty);
        }
        if let Some(c) = name.chars().find(|c| c.is_whitespace() || c.is_control()) {
            return Err(ModelNameError::BadChar(c));
        }
        if name.starts_with('-') {
            return Err(ModelNameError::LeadingDash);
        }
        Ok(ModelName(name.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ModelName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_names_parse_as_one_argv_word() {
        for ok in ["opus", "gpt-5.5", "anthropic/claude-opus-5-5", "sonnet[1m]", " haiku "] {
            assert_eq!(ModelName::parse(ok).map(|m| m.as_str().to_string()), Ok(ok.trim().to_string()));
        }
        assert_eq!(ModelName::parse("  "), Err(ModelNameError::Empty));
        assert_eq!(ModelName::parse("claude opus"), Err(ModelNameError::BadChar(' ')));
        assert_eq!(ModelName::parse("op\tus"), Err(ModelNameError::BadChar('\t')));
        assert_eq!(ModelName::parse("--help"), Err(ModelNameError::LeadingDash));
    }
}
