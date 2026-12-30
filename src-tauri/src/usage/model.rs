use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Codex,
    Claude,
    Agy,
}

impl Tool {
    pub const ALL: [Self; 3] = [Self::Codex, Self::Claude, Self::Agy];

    pub fn program(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Agy => "agy",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    pub used: f64,
    pub reset_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Daily {
    pub today: u64,
    pub week: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Reading {
    pub tool: Tool,
    pub email: Option<String>,
    pub plan: Option<String>,
    pub five: Option<Limit>,
    pub week: Option<Limit>,
    pub tokens: Option<Daily>,
    /// When the limits were last known to be right.
    pub checked_at: Option<i64>,
    /// Whether the last query for the limits failed.
    pub failed: bool,
}

impl Reading {
    pub fn empty(tool: Tool) -> Self {
        Self {
            tool,
            email: None,
            plan: None,
            five: None,
            week: None,
            tokens: None,
            checked_at: None,
            failed: false,
        }
    }
}

pub fn mask_email(raw: &str) -> Option<String> {
    let (local, domain) = raw.trim().split_once('@')?;
    if local.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || raw.trim().chars().any(char::is_whitespace)
    {
        return None;
    }
    let prefix = if local.chars().count() > 3 {
        local.chars().take(3).collect::<String>()
    } else {
        String::new()
    };
    Some(format!("{prefix}***@{domain}"))
}

pub fn valid_limit(used: f64, reset_at: Option<i64>, now: i64) -> Option<Limit> {
    if !(0.0..=100.0).contains(&used) || reset_at.is_some_and(|time| time <= now) {
        return None;
    }
    Some(Limit { used, reset_at })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_fixed_width() {
        assert_eq!(
            mask_email("abcdef@example.com").as_deref(),
            Some("abc***@example.com")
        );
        assert_eq!(
            mask_email("xy@example.com").as_deref(),
            Some("***@example.com")
        );
        assert_eq!(
            mask_email("abc@example.com").as_deref(),
            Some("***@example.com")
        );
        assert_eq!(mask_email("bad"), None);
        assert_eq!(mask_email("a@b@c.com"), None);
    }

    #[test]
    fn invalid_limit() {
        assert!(valid_limit(-1., None, 1).is_none());
        assert!(valid_limit(101., None, 1).is_none());
        assert!(valid_limit(f64::NAN, None, 1).is_none());
        assert!(valid_limit(1., Some(10), 10).is_none());
        assert_eq!(valid_limit(0., Some(11), 10).unwrap().used, 0.);
    }
}
