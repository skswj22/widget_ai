use super::{Identity, json};
use serde_json::Value;

pub(super) fn identity(data: &Value) -> Option<Identity> {
    if data["loggedIn"] != true {
        return None;
    }
    super::identity(data["email"].as_str()?, data["subscriptionType"].as_str())
}

pub(super) fn account() -> Option<Identity> {
    identity(&json("claude", &["auth", "status", "--json"])?)
}
