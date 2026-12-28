---
title: Use the API with a token
sidebar:
  order: 9
---

An API token lets a script, a plugin or an AI assistant act on your library without
your password. Each token carries only the permissions you give it, and you can revoke
it at any time.

## Create a token

1. In the web app, open **Preferences → Developer** and choose **Issue token**.
2. Name it after where it will live, such as `Backup script`.
3. Pick its permissions and an expiry of 30, 90 or 365 days, or none.
4. Copy the token. It starts with `ind_` and is shown once; Indelible keeps only a
   hash of it.

## Call the API

Send the token in the `Authorization` header:

```bash
curl -H "Authorization: Bearer ind_..." https://read.example.com/api/v1/tags
```

A token can describe itself, which is a quick way to check that it works and what it
may do:

```bash
curl -H "Authorization: Bearer ind_..." https://read.example.com/api/v1/tokens/current
```

Every operation a token can call is listed in the [API reference](/docs/reference/api/),
with the permission it needs. Your own instance serves the same reference at
`/swagger-ui/`, where you can try calls against your library.

## Permissions

| Permission | Covers |
| --- | --- |
| `library:read`, `library:write` | Documents, highlights, notes, tags, collections, search and imports |
| `feeds:read`, `feeds:write` | Subscriptions, deliveries, email aliases and email senders |
| `integrations:read`, `integrations:write` | Connections, their configuration, status and previews |
| `webhooks:read`, `webhooks:write` | Webhook endpoints, delivery history, tests and secret rotation |
| `ai:read`, `ai:write` | AI and voice configuration, and your Mila conversations: `ai:read` can read them, `ai:write` can start and delete them |
| `ai:use` | Calling models: Mila, search by meaning, voice generation |
| `obsidian:sync` | The Obsidian plugin's export and sync |

A write permission includes the matching read permission. Give a token the least it
needs: a backup script only needs `library:read`.

## Revoke and expiry

Revoke a token from the same page. It stops working immediately, and so does a token
that has passed its expiry. Tokens are separate from your password: changing your
password leaves them working, so revoke the ones you no longer trust.
