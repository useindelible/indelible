---
title: Sync to Obsidian
sidebar:
  order: 6
---

The Indelible Obsidian plugin pulls your highlights and saved documents into your
vault as markdown. It's a one-way sync: Indelible writes into the vault and your
edits there are never sent back.

## Install the plugin

The plugin isn't in the Obsidian community registry yet, so install it manually:

1. Copy the built plugin files into `<your-vault>/.obsidian/plugins/indelible/`
   (or add the repo through the BRAT community plugin).
2. In Obsidian, open **Settings → Community plugins**, enable **Indelible**.

## Configure

In the plugin's settings:

1. **API token**: create an API token for your account in Indelible, then select it
   in the plugin (it's read from Obsidian's secret storage).
2. **API base URL**: your Indelible instance (self-hosters point this at their own
   URL).
3. **Base folder**: where synced notes are written (default `Indelible/`).
4. **Sync interval**: manual, hourly, every 12 hours, daily, or weekly, plus an optional
   sync when the vault opens.

## Sync

Run **Sync your data now** from the command palette, or let the scheduled sync run.
The plugin appends new highlights and documents into your chosen folder; with
append-only mode your own edits to those notes are preserved. Customize the markdown
template from **Settings → Integrations → Obsidian** in the Indelible web app.

## Full document text

Turn on **Export full Reader documents** in the same settings to also get each
document's full text, in a separate note linked from its highlights note. Articles
come through as Markdown, so their headings, links, lists and images survive. PDFs and
EPUBs come through as the plain text Indelible extracted from them. The title is left
off the top, since the highlights note already shows it.

Text from a web page can't act on your vault. Anything in it that Obsidian or a common
plugin would act on, such as `[[links]]`, `%%comments%%`, Dataview queries or Templater
tags, is changed just enough to stay ordinary text. This applies to full-text notes and
to highlights. It looks the same, but a copy of it may hold an invisible character.

Earlier versions of Indelible wrote every full-text note as plain text, articles
included. Each of those notes becomes Markdown the next time its document syncs for
another reason, such as a new highlight. A full-text note you have edited is never
overwritten. To convert them all at once, run a full resync: turn on **Resync deleted
files** in the plugin, delete the base folder, and sync. That rewrites every note in
the folder, so keep a copy of any note you have edited first.

No operator configuration is needed. The plugin authenticates with your personal API
token, so it works against any instance.
