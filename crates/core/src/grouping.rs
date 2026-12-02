//! How a namespaced SDK groups operations (`grouping` in poolster.json):
//!
//! - `tag` (default): by each operation's first OpenAPI tag, as before.
//! - `path`: by its first fixed path segment, the product or area
//!   (`/email/campaigns` → `client.email.listCampaigns()`).
//! - `nested`: by that segment, then by the operation's tag
//!   (`client.email.campaigns.list()`); when the tag only repeats the segment
//!   (`/webhooks` tagged Webhooks), the methods sit on the first level.
//!
//! Applied once to the API before generation: the first tag becomes the
//! group, so every language groups the same way through the tag it already
//! reads. `nested` also records the second level as the
//! `poolster.sdk.subresource` annotation; a language that can't nest groups
//! by the first level.

use anyhow::{Result, bail};
use serde_json::Value;

use crate::ast::{Api, Operation};

pub const SUBRESOURCE_ANNOTATION: &str = "poolster.sdk.subresource";
const GROUPING_ANNOTATION: &str = "poolster.sdk.grouping";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResourceGrouping {
    #[default]
    Tag,
    Path,
    Nested,
}

impl ResourceGrouping {
    pub fn parse(value: &str) -> Result<Self> {
        Ok(match value {
            "tag" => Self::Tag,
            "path" => Self::Path,
            "nested" => Self::Nested,
            other => bail!("grouping must be \"tag\", \"path\" or \"nested\", got {other:?}"),
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tag => "tag",
            Self::Path => "path",
            Self::Nested => "nested",
        }
    }
}

/// Regroups the API's operations. `tag` changes nothing.
pub fn apply_grouping(api: &mut Api, grouping: ResourceGrouping) {
    if grouping == ResourceGrouping::Tag {
        return;
    }
    api.annotations.insert(
        GROUPING_ANNOTATION.into(),
        Value::String(grouping.as_str().into()),
    );
    for operation in &mut api.operations {
        let Some(area) = first_segment(&operation.path) else {
            continue;
        };
        let tags = operation
            .annotations
            .get("tags")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let tag = tags.first().and_then(Value::as_str).map(str::to_owned);
        if grouping == ResourceGrouping::Nested {
            if let Some(tag) = tag.filter(|tag| !same_name(tag, &area)) {
                operation
                    .annotations
                    .insert(SUBRESOURCE_ANNOTATION.into(), Value::String(tag));
            }
        }
        let mut regrouped = vec![Value::String(area)];
        regrouped.extend(tags.into_iter().skip(1));
        operation
            .annotations
            .insert("tags".into(), Value::Array(regrouped));
    }
}

/// The API's grouping, as applied (`tag` when none was).
pub fn api_grouping(api: &Api) -> ResourceGrouping {
    api.annotations
        .get(GROUPING_ANNOTATION)
        .and_then(Value::as_str)
        .and_then(|value| ResourceGrouping::parse(value).ok())
        .unwrap_or_default()
}

/// The second level of a `nested` grouping, if this operation has one.
pub fn subresource(operation: &Operation) -> Option<&str> {
    operation
        .annotations
        .get(SUBRESOURCE_ANNOTATION)
        .and_then(Value::as_str)
}

fn first_segment(path: &str) -> Option<String> {
    path.split('/')
        .find(|segment| !segment.is_empty())
        .filter(|segment| !segment.starts_with('{') && !segment.starts_with(':'))
        .map(str::to_owned)
}

/// `Webhooks` and `webhooks`, `API keys` and `api-keys`.
fn same_name(left: &str, right: &str) -> bool {
    let key = |value: &str| {
        value
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect::<String>()
    };
    key(left) == key(right)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::HttpMethod;

    fn operation(id: &str, path: &str, tag: Option<&str>) -> Operation {
        let mut operation = Operation {
            id: id.into(),
            method: HttpMethod::Get,
            path: path.into(),
            ..Default::default()
        };
        if let Some(tag) = tag {
            operation
                .annotations
                .insert("tags".into(), serde_json::json!([tag, "Extra"]));
        }
        operation
    }

    fn api() -> Api {
        Api {
            name: "Test".into(),
            version: "1".into(),
            operations: vec![
                operation("listEmailCampaigns", "/email/campaigns", Some("Campaigns")),
                operation("listWebhooks", "/webhooks", Some("Webhooks")),
                operation("listCrmLists", "/crm/lists", None),
                operation("root", "/{id}", Some("Things")),
            ],
            ..Default::default()
        }
    }

    fn tags(api: &Api, index: usize) -> Value {
        api.operations[index].annotations["tags"].clone()
    }

    #[test]
    fn tag_grouping_changes_nothing() {
        let mut grouped = api();
        apply_grouping(&mut grouped, ResourceGrouping::Tag);
        assert_eq!(grouped, api());
        assert_eq!(api_grouping(&grouped), ResourceGrouping::Tag);
    }

    #[test]
    fn path_grouping_uses_the_first_segment() {
        let mut api = api();
        apply_grouping(&mut api, ResourceGrouping::Path);
        assert_eq!(tags(&api, 0), serde_json::json!(["email", "Extra"]));
        assert_eq!(tags(&api, 1), serde_json::json!(["webhooks", "Extra"]));
        assert_eq!(tags(&api, 2), serde_json::json!(["crm"]));
        // A path that starts with a parameter keeps its tag.
        assert_eq!(tags(&api, 3), serde_json::json!(["Things", "Extra"]));
        assert!(api.operations.iter().all(|op| subresource(op).is_none()));
        assert_eq!(api_grouping(&api), ResourceGrouping::Path);
    }

    #[test]
    fn nested_grouping_keeps_the_tag_as_a_second_level() {
        let mut api = api();
        apply_grouping(&mut api, ResourceGrouping::Nested);
        assert_eq!(tags(&api, 0), serde_json::json!(["email", "Extra"]));
        assert_eq!(subresource(&api.operations[0]), Some("Campaigns"));
        // Webhooks only repeats `webhooks`: its methods sit on the first level.
        assert_eq!(subresource(&api.operations[1]), None);
        assert_eq!(subresource(&api.operations[2]), None);
        assert_eq!(api_grouping(&api), ResourceGrouping::Nested);
    }

    #[test]
    fn parses_only_known_values() {
        assert_eq!(
            ResourceGrouping::parse("nested").unwrap(),
            ResourceGrouping::Nested
        );
        assert!(ResourceGrouping::parse("deep").is_err());
    }
}
