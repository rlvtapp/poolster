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
