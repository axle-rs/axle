---
title: Single sign-on
description: Let the members of an Axle Cloud organization sign in through your own OpenID Connect identity provider.
---

An organization on the Team plan can let its members in through its own identity provider over OpenID Connect: Okta, Microsoft Entra ID, Google Workspace, Keycloak, a GitLab of your own and the like.

## Set it up

An owner sets it up on the Single sign-on page:

1. In your identity provider, register an application with the redirect address the page shows:

    ```text
    https://cloud.example.com/auth/sso/acme/callback
    ```

2. Enter the provider's issuer address, the client ID and the client secret.

Axle Cloud reads the provider's endpoints from `<issuer>/.well-known/openid-configuration`, signs people in with the authorization code flow and PKCE, and asks for the `openid profile email` scopes.

## Signing in

Members pick Use single sign-on on the sign-in page and give the organization's address. Whoever the provider lets in joins the organization with the role set as Role for single sign-on under Members.

Someone who signs in through the provider is a person of their own: if they also sign in with GitHub, those are two accounts.

## Require it

With Members must sign in this way on, a member or admin who signed in another way is sent to the provider before they can open the organization. Owners are let in either way, so a broken provider can't lock everyone out, and tokens keep working.
