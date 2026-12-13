---
title: Use the command line (ind)
sidebar:
  order: 11
---

`ind` works with your library from a terminal or a script: save a page, search, read a
document, tag, highlight, export. It signs in with an [API token](/docs/how-to/api-tokens/)
and can do only what that token allows.

## Install

Build it from source with Rust 1.94.1 or newer:

```bash
cargo install --locked --git https://github.com/useindelible/indelible ind-cli
```

This installs a single `ind` binary. It needs an instance that serves MCP, which is the
default.

## Sign in

Create a token under **Preferences → Developer**, then:

```bash
ind login https://read.example.com
```

`ind` asks for the token, checks it against the instance, and remembers both: the
address in a small config file, the token in your system keychain. `ind status` shows
which instance is in use and whether the token can read or also change the library.
`ind logout` forgets both.

In a script or a CI job, set the two environment variables instead. They take
precedence over what `ind login` stored:

```bash
export IND_URL=https://read.example.com
export IND_API_KEY=ind_...
```

## Commands

```bash
ind save https://example.com/article --tag rust --to later
ind search "ownership and borrowing"
ind list --in later --unread --limit 20
ind get doc_...                      # details and text; --offset pages a long document
ind move doc_... doc_... --to archive
ind tag add doc_... rust systems
ind highlights list --document doc_...
ind highlights search "the key rule"
ind highlights add doc_... "Each value has one owner." --note "worth keeping"
ind export --since 2026-01-01T00:00:00Z
```

`ind <command> --help` lists every flag, and works offline.

Documents are named by the id that `ind list` and `ind search` print. `ind save` can
take the content itself with `--markdown-file` or `--html-file` instead of fetching the
page. `ind export` waits for the ZIP and prints a download link that works for fifteen
minutes. Pass `--no-wait` to return at once with the export's id, and
`ind export --id <id>` later to pick it up.

## Scripts

Add `--json` to any command to get the full result as JSON on standard output:

```bash
ind list --in inbox --json | jq -r '.documents[].id'
```

A command exits with a non-zero status when it fails, when the token is not allowed to
do it, and when any item of a multi-item command such as `ind move` fails. Errors go to
standard error.
