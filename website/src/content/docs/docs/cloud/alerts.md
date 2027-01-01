---
title: Alerts
description: Send Axle Cloud alerts about failed CI runs, a low cache hit rate, a reached spending limit and expiring tokens to a webhook or an inbox.
---

Alerts tell a chat channel, your own service or an inbox when something needs a look. Owners and admins set them up under Alerts.

## What can be sent

| Alert                  | When                                                 |
| ---------------------- | ---------------------------------------------------- |
| Failed runs            | A CI run finished with failed tasks                  |
| Low hit rate           | The cache hit rate fell under the percentage you set |
| Spending limit reached | The month's bill reached the limit set under Billing |
| Token about to expire  | An access token expires within 7 days                |

Each webhook and each address chooses which of these it hears about.

## Webhooks

Add webhook takes a name and an address. Slack incoming webhooks work as they are; any other address gets the alert as JSON. Send a test once it is added, and the row shows how the last delivery went.

## Email

Add email takes a person's address or a list your team reads. It gets one email for each thing that needs a look.

Removing a webhook or an address stops its alerts at once.
