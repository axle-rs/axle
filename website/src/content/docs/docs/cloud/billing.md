---
title: Billing and usage
description: Axle Cloud's Free and Team plans, what is counted, invoices, failed payments and a monthly spending limit.
---

Axle Cloud charges per CI run and machine minute, never per person. Runs on your own machines are free and never counted.

## Plans

| Plan | What it includes                                                                                     |
| ---- | ---------------------------------------------------------------------------------------------------- |
| Free | A monthly allowance of CI runs and machine minutes, and an amount of cache storage                   |
| Team | The same allowance, then a price per 1,000 CI runs and per 1,000 machine minutes, and single sign-on |

The Billing page shows the allowance and both prices. On the free plan, CI reports stop being taken once the month's runs are used and builds stop starting once its machine minutes are used. The cache keeps working throughout.

A minute on a hosted machine counts by the machine's size: half a minute on a small one, one on a medium one, two on a large one and four on an extra large one. A machine of your own always counts one.

## Upgrade

An owner picks Upgrade to Team and saves a card on Stripe's page. Nothing is charged then. The Team plan starts once Stripe confirms the card, usually within a minute.

## Invoices

A month on the Team plan is invoiced when it ends, on the first of the next month (UTC), and the card on file is charged. A month within the allowance costs nothing. Switching back to Free invoices the month so far at once.

Manage payment opens Stripe, which keeps the card: change the card, the billing address or the tax ID there, and download past invoices.

## A failed payment

A failed charge shows on the Billing page as Payment failed, with the day to pay by, and is tried again. An invoice still unpaid after that day moves the organization to the free plan, which the Activity page records. Paying clears the notice; upgrading again is the owner's step.

## Spending limit

An owner can set a monthly spending limit. Once the month's estimated charge reaches it, CI reports and distributed builds are refused until the limit is raised or the month ends. The cache keeps working.

## Billing contact

The billing contact gets an email when an invoice is issued and when the spending limit is reached. [Alerts](/docs/cloud/alerts/) can send the same to a webhook.

## Usage

The Usage page shows what each month used of the plan: CI runs, machine minutes and storage, per day and by repository, with a CSV export.
