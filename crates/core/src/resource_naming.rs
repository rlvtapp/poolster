//! The method name an operation gets on its resource in a namespaced SDK
//! (`client.campaigns.list` for `listEmailCampaigns`), shared by every
//! language so they agree. Plugins apply their own casing to the result.
//!
//! The operationId's words, minus:
//! 1. the resource's own name, plural or singular, wherever it follows the
//!    verb (`listCampaigns`, `getCampaign` → `list`, `get`;
//!    `requestCampaignReview` → `requestReview`), or else its plural at the
//!    start (`campaignsList` → `list`);
//! 2. any word that only repeats the API's scope: the first path segment, when
//!    another fixed segment follows it (`/email/campaigns`: `listEmailCampaigns`
//!    → `list`; `/crm/objects/...`: `createCrmObject` → `create`);
//! 3. on a nested resource (`client.pages.comments`), the area it sits in
//!    (`listPageComments` → `list`).
//!
//! When what's left after the verb is a parent the path names
//! (`/contacts/{id}/notes`: `listContactNotes` → `listContact`), it reads as
//! `listForContact`.
//!
//! The first word (the verb) always stays, and a name is never emptied: when
//! nothing would be left, the whole operationId is used.

use crate::ast::Operation;
use crate::grouping::subresource;

/// Lower camel case, like the operationId it comes from: callers recase it.
pub fn resource_method_name(operation: &Operation, resource: &str) -> String {
    let words = words(&operation.id);
    let resource_words = words_lower(resource);
    if words.len() < 2 || resource_words.is_empty() {
        return lower_camel(&words);
    }
    let lower = words
        .iter()
        .map(|word| word.to_ascii_lowercase())
        .collect::<Vec<_>>();

    let mut kept: Vec<usize> = (0..words.len()).collect();
    let before = kept.len();
    drop_after_verb(&mut kept, &lower, &forms(&resource_words));
    // At the start only in its plural form, as a namespace prefix
    // (`campaignsList`): a singular one there is usually the verb (`sendEmail`
    // on `sends`).
    if kept.len() == before
        && resource_words.len() < lower.len()
        && lower[..resource_words.len()] == resource_words[..]
    {
        kept = (resource_words.len()..words.len()).collect();
    }

    if let Some(scope) = scope_segment(&operation.path) {
        drop_after_verb(&mut kept, &lower, &[words_lower(&scope)]);
    }
    if subresource(operation).is_some() {
        if let Some(area) = first_fixed_segment(&operation.path) {
            drop_after_verb(&mut kept, &lower, &forms(&words_lower(&area)));
        }
    }

    if kept.is_empty() {
        return lower_camel(&words);
    }
    let mut result = kept.iter().map(|&at| words[at].clone()).collect::<Vec<_>>();
    let tail = kept[1..]
        .iter()
        .map(|&at| lower[at].clone())
        .collect::<Vec<_>>();
    // Only for the resource's own collection under a parent
    // (`/contacts/{id}/notes`), not an action on it (`/domains/{id}/verify`).
    let under_parent = last_fixed_segment(&operation.path)
        .is_some_and(|last| forms(&resource_words).contains(&words_lower(&last)));
    if under_parent && !tail.is_empty() && parents(&operation.path).contains(&tail) {
        result.insert(1, "For".into());
    }
    lower_camel(&result)
}

/// Removes every run of words matching one of `forms`, after the verb, as
/// long as the verb keeps something after it or nothing at all.
fn drop_after_verb(kept: &mut Vec<usize>, lower: &[String], forms: &[Vec<String>]) {
    for form in forms {
        if form.is_empty() {
            continue;
        }
        let mut index = 1;
        while index + form.len() <= kept.len() {
            let matches = kept[index..index + form.len()]
                .iter()
                .zip(form)
                .all(|(&at, word)| lower[at] == *word);
            if matches {
                kept.drain(index..index + form.len());
            } else {
                index += 1;
            }
        }
    }
}

fn forms(words: &[String]) -> Vec<Vec<String>> {
    let singular = singular(words);
    if singular == words {
        vec![words.to_vec()]
    } else {
        vec![words.to_vec(), singular]
    }
}

/// Fixed segments followed by a parameter, before the last (`contacts` in
/// `/contacts/{id}/notes`), singular and split into words.
fn parents(path: &str) -> Vec<Vec<String>> {
    let segments = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();
    // The last fixed segment is the thing itself (`entries` in
    // `/lists/{list}/entries/{entry}`), not a parent.
    let last_fixed = segments.iter().rposition(|segment| is_fixed(segment));
    segments
        .windows(2)
        .enumerate()
        .filter(|(at, pair)| Some(*at) != last_fixed && is_fixed(pair[0]) && !is_fixed(pair[1]))
        .map(|(_, pair)| singular(&words_lower(pair[0])))
        .collect()
}

fn is_fixed(segment: &str) -> bool {
    !segment.starts_with('{') && !segment.starts_with(':')
}

fn last_fixed_segment(path: &str) -> Option<String> {
    path.split('/')
        .rfind(|segment| !segment.is_empty() && is_fixed(segment))
        .map(str::to_owned)
}

fn first_fixed_segment(path: &str) -> Option<String> {
    path.split('/')
        .find(|segment| !segment.is_empty())
        .filter(|segment| is_fixed(segment))
        .map(str::to_owned)
}

/// The first path segment when a fixed segment follows it: a product or area
/// prefix (`/email/campaigns`), never a parent resource (`/contacts/{id}`).
fn scope_segment(path: &str) -> Option<String> {
    let mut segments = path.split('/').filter(|segment| !segment.is_empty());
    let first = segments.next()?;
    let next = segments.next()?;
    (is_fixed(first) && is_fixed(next)).then(|| first.to_string())
}

fn singular(words: &[String]) -> Vec<String> {
    let mut words = words.to_vec();
    if let Some(last) = words.last_mut() {
        if let Some(stem) = last.strip_suffix("ies").filter(|stem| !stem.is_empty()) {
            *last = format!("{stem}y");
        } else if ["xes", "ches", "shes", "sses", "zes"]
            .iter()
            .any(|ending| last.ends_with(ending))
        {
            last.truncate(last.len() - 2);
        } else if last.len() > 1 && last.ends_with('s') && !last.ends_with("ss") {
            last.pop();
        }
    }
    words
}

fn words_lower(value: &str) -> Vec<String> {
    words(value)
        .into_iter()
        .map(|word| word.to_ascii_lowercase())
        .collect()
}

/// `listEmailCampaigns`, `list_email_campaigns`, `ListEmailCampaigns` and
/// `list-email-campaigns` all split the same way; `getHTTPStatus` keeps the
/// acronym together (`get`, `HTTP`, `Status`).
fn words(value: &str) -> Vec<String> {
    let chars = value.chars().collect::<Vec<_>>();
    let mut words = Vec::new();
    let mut current = String::new();
    for (index, &c) in chars.iter().enumerate() {
        if !c.is_ascii_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        let previous = index.checked_sub(1).map(|at| chars[at]);
        let next = chars.get(index + 1).copied();
        let boundary = c.is_ascii_uppercase()
            && !current.is_empty()
            && previous.is_some_and(|p| {
                p.is_ascii_lowercase()
                    || p.is_ascii_digit()
                    || (p.is_ascii_uppercase() && next.is_some_and(|n| n.is_ascii_lowercase()))
            });
        if boundary {
            words.push(std::mem::take(&mut current));
        }
        current.push(c);
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn lower_camel(words: &[String]) -> String {
    let mut result = String::new();
    for (index, word) in words.iter().enumerate() {
        if index == 0 {
            result.push_str(&word.to_ascii_lowercase());
        } else {
            let mut chars = word.chars();
            if let Some(first) = chars.next() {
                result.push(first.to_ascii_uppercase());
                result.push_str(&chars.as_str().to_ascii_lowercase());
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::HttpMethod;

    fn name(id: &str, path: &str, resource: &str) -> String {
        resource_method_name(
            &Operation {
                id: id.into(),
                method: HttpMethod::Get,
                path: path.into(),
                ..Default::default()
            },
            resource,
        )
    }

    #[test]
    fn strips_the_resource_name() {
        assert_eq!(name("listWebhooks", "/webhooks", "webhooks"), "list");
        assert_eq!(name("getWebhook", "/webhooks/{id}", "webhooks"), "get");
        assert_eq!(
            name(
                "listWebhookDeliveries",
                "/webhooks/{id}/deliveries",
                "webhooks"
            ),
            "listDeliveries"
        );
        assert_eq!(name("createContact", "/contacts", "contacts"), "create");
        assert_eq!(name("listActivities", "/activities", "activities"), "list");
        assert_eq!(name("getActivity", "/activities/{id}", "activities"), "get");
        assert_eq!(
            name("createEmailInbox", "/email/inboxes", "inboxes"),
            "create"
        );
        assert_eq!(name("getMatch", "/matches/{id}", "matches"), "get");
        assert_eq!(name("deleteBlock", "/blocks/{id}", "blocks"), "delete");
        assert_eq!(
            name("listEmailApiKeys", "/email/api-keys", "apiKeys"),
            "list"
        );
        assert_eq!(
            name("list_email_api_keys", "/email/api-keys", "api_keys"),
            "list"
        );
    }

    #[test]
    fn drops_words_that_only_repeat_the_scope() {
        assert_eq!(
            name("listEmailCampaigns", "/email/campaigns", "campaigns"),
            "list"
        );
        assert_eq!(
            name(
                "scheduleEmailCampaign",
                "/email/campaigns/{id}/schedule",
                "campaigns"
            ),
            "schedule"
        );
        assert_eq!(
            name(
                "listEmailCampaignOptions",
                "/email/campaigns/options",
                "campaigns"
            ),
            "listOptions"
        );
        assert_eq!(
            name(
                "requestEmailCampaignReview",
                "/email/campaigns/{id}/review",
                "campaigns"
            ),
            "requestReview"
        );
        assert_eq!(name("listCrmLists", "/crm/lists", "crm"), "listLists");
        assert_eq!(
            name(
                "upsertCrmRecord",
                "/crm/objects/{object}/records/upsert",
                "crm"
            ),
            "upsertRecord"
        );
        assert_eq!(
            name("listScheduleBookings", "/schedule/bookings", "schedule"),
            "listBookings"
        );
        assert_eq!(name("sendEmail", "/email/emails", "sends"), "send");
        assert_eq!(
            name(
                "listEmailContactTopics",
                "/email/contacts/{id}/topics",
                "topics"
            ),
            "listForContact"
        );
    }

    #[test]
    fn keeps_parents_the_verb_and_a_whole_name() {
        // `contacts` is a parent here (a parameter follows), not a scope.
        assert_eq!(
            name("listContactNotes", "/contacts/{id}/notes", "notes"),
            "listForContact"
        );
        // The verb is never dropped, even when it matches the scope.
        assert_eq!(name("emailInvoice", "/email/invoices", "invoices"), "email");
        assert_eq!(name("search", "/pages/search", "pages"), "search");
        assert_eq!(name("pages", "/pages", "pages"), "pages");
        assert_eq!(name("getHTTPStatus", "/status", "status"), "getHttp");
    }

    #[test]
    fn drops_the_resource_wherever_it_follows_the_verb() {
        assert_eq!(
            name(
                "listCrmListAttributes",
                "/crm/lists/{list}/attributes",
                "lists"
            ),
            "listAttributes"
        );
        assert_eq!(
            name("getListEntry", "/lists/{list}/entries/{entry}", "lists"),
            "getEntry"
        );
        assert_eq!(
            name("rotateWebhookSecret", "/webhooks/{id}/secret", "webhooks"),
            "rotateSecret"
        );
        assert_eq!(
            name(
                "createSuppressionBatch",
                "/email/suppressions/batch",
                "suppressions"
            ),
            "createBatch"
        );
        assert_eq!(
            name("getPageMarkdown", "/pages/{id}/markdown", "pages"),
            "getMarkdown"
        );
        assert_eq!(
            name(
                "getHostBookingLimits",
                "/schedule/hosts/{id}/limits",
                "hosts"
            ),
            "getBookingLimits"
        );
        assert_eq!(name("listApiKeys", "/api-keys", "apiKeys"), "list");
    }

    #[test]
    fn an_action_under_a_parent_gets_no_for() {
        assert_eq!(
            name(
                "verifyEmailDomain",
                "/email/domains/{id}/verify",
                "configuration"
            ),
            "verifyDomain"
        );
        assert_eq!(
            name(
                "replayWebhookDelivery",
                "/webhooks/{id}/deliveries/{delivery_id}/replay",
                "webhooks"
            ),
            "replayDelivery"
        );
    }

    #[test]
    fn a_nested_resource_drops_its_area() {
        let nested = |id: &str, path: &str, resource: &str| {
            let mut operation = Operation {
                id: id.into(),
                method: HttpMethod::Get,
                path: path.into(),
                ..Default::default()
            };
            operation.annotations.insert(
                crate::grouping::SUBRESOURCE_ANNOTATION.into(),
                serde_json::Value::String(resource.into()),
            );
            resource_method_name(&operation, resource)
        };
        assert_eq!(
            nested("listPageComments", "/pages/{id}/comments", "comments"),
            "list"
        );
        assert_eq!(
            nested("createPageComment", "/pages/{id}/comments", "comments"),
            "create"
        );
        assert_eq!(
            nested(
                "listEmailContactTopics",
                "/email/contacts/{id}/topics",
                "topics"
            ),
            "listForContact"
        );
        assert_eq!(
            nested("listEmailCampaigns", "/email/campaigns", "campaigns"),
            "list"
        );
    }
}
