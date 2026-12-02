//! The method name an operation gets on its resource in a namespaced SDK
//! (`client.campaigns.list` for `listEmailCampaigns`), shared by every
//! language so they agree. Plugins apply their own casing to the result.
//!
//! The operationId's words, minus:
//! 1. the resource's own name at the end, plural or singular (`listCampaigns`,
//!    `getCampaign` → `list`, `get`), or else its plural at the start
//!    (`campaignsList` → `list`);
//! 2. any word that only repeats the API's scope: the first path segment, when
//!    another fixed segment follows it (`/email/campaigns`: `listEmailCampaigns`
//!    → `list`; `/crm/objects/...`: `createCrmObject` → `create`).
//!
//! The first word (the verb) always stays, and a name is never emptied: when
//! nothing would be left, the whole operationId is used.

use crate::ast::Operation;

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
    let forms = [resource_words.clone(), singular(&resource_words)];

    let mut kept: Vec<usize> = (0..words.len()).collect();
    'strip: for form in &forms {
        if form.len() >= lower.len() {
            continue;
        }
        if lower[lower.len() - form.len()..] == form[..] {
            kept.truncate(lower.len() - form.len());
            break 'strip;
        }
    }
    // At the start only in its plural form, as a namespace prefix
    // (`campaignsList`): a singular one there is usually the verb (`sendEmail`
    // on `sends`).
    if kept.len() == words.len()
        && resource_words.len() < lower.len()
        && lower[..resource_words.len()] == resource_words[..]
    {
        kept = (resource_words.len()..words.len()).collect();
    }

    if let Some(scope) = scope_segment(&operation.path) {
        let scope = words_lower(&scope);
        if !scope.is_empty() {
            let mut index = 1;
            while index + scope.len() <= kept.len() {
                let candidate = kept[index..index + scope.len()]
                    .iter()
                    .map(|&at| lower[at].as_str())
                    .collect::<Vec<_>>();
                if candidate == scope && kept.len() > scope.len() {
                    kept.drain(index..index + scope.len());
                } else {
                    index += 1;
                }
            }
        }
    }

    if kept.is_empty() {
        return lower_camel(&words);
    }
    lower_camel(&kept.iter().map(|&at| words[at].clone()).collect::<Vec<_>>())
}

/// The first path segment when a fixed segment follows it: a product or area
/// prefix (`/email/campaigns`), never a parent resource (`/contacts/{id}`).
fn scope_segment(path: &str) -> Option<String> {
    let mut segments = path.split('/').filter(|segment| !segment.is_empty());
    let first = segments.next()?;
    let next = segments.next()?;
    let fixed = |segment: &str| !segment.starts_with('{') && !segment.starts_with(':');
    (fixed(first) && fixed(next)).then(|| first.to_string())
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
            "listWebhookDeliveries"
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
            "listCampaignOptions"
        );
        assert_eq!(
            name(
                "requestEmailCampaignReview",
                "/email/campaigns/{id}/review",
                "campaigns"
            ),
            "requestCampaignReview"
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
            "listContact"
        );
    }

    #[test]
    fn keeps_parents_the_verb_and_a_whole_name() {
        // `contacts` is a parent here (a parameter follows), not a scope.
        assert_eq!(
            name("listContactNotes", "/contacts/{id}/notes", "notes"),
            "listContact"
        );
        // The verb is never dropped, even when it matches the scope.
        assert_eq!(name("emailInvoice", "/email/invoices", "invoices"), "email");
        assert_eq!(name("search", "/pages/search", "pages"), "search");
        assert_eq!(name("pages", "/pages", "pages"), "pages");
        assert_eq!(name("getHTTPStatus", "/status", "status"), "getHttp");
    }
}
