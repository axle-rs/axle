---
title: Members and roles
description: Invite people to an Axle Cloud organization, choose what each may change, and see who changed what.
---

## Roles

| Role   | What it may do                                                        |
| ------ | --------------------------------------------------------------------- |
| Member | Reads runs, builds and the cache. Changes nothing.                    |
| Admin  | Also manages tokens, people, alerts and settings.                     |
| Owner  | Everything, with billing, other owners and deleting the organization. |

An organization always keeps at least one owner. Transfer ownership makes someone else the owner and you an admin.

## Invite people

Owners and admins invite people under Members, by email or with a link to send yourself. A link is for one person: it works once and isn't shown again. Invitations last seven days unless you change Invitations last, and can be withdrawn before they are accepted, one at a time or all at once.

## Members from GitHub

When the organization is connected to a GitHub organization, an owner or admin can turn on Members from GitHub under Members, Who gives access. Everyone in the GitHub organization who signs in with GitHub then joins as a member, with no invitation. Someone who leaves the GitHub organization is removed here within the hour, or at once with Sync now.

Only people who joined this way are ever removed by it. People you invited, and owners, stay.

## Change or remove

Change someone's role or remove them from their row. Someone who is removed loses access at once.

Anyone can leave an organization from their own [Account](/docs/cloud/account/) page, except its last owner.

## Organization settings

Under General an owner or admin sets the organization's name, picture and address, and:

| Setting         | What it does                                                              |
| --------------- | ------------------------------------------------------------------------- |
| Keep data for   | How many days runs and cache entries are kept                             |
| Keep task logs  | Off: a run shows which task failed, not what it printed                   |
| CI minute price | What a minute of CI costs you, so the time the cache saves shows as money |

Only an owner can delete the organization, which deletes its runs, tokens, members and cache entries for good.

## Activity

The Activity page lists who changed what: tokens, members, settings, billing, stopped builds and cleared cache entries. Search it by person, token or repository, or filter by the kind of change.
