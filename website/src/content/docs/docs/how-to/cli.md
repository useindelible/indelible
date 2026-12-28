---
title: Use the command line (ind)
sidebar:
  order: 11
---

`ind` works with your library from a terminal or a script: save a page, search, read a
document, tag, highlight, export. It signs in with an [API token](/docs/how-to/api-tokens/)
and can do only what that token allows.

## Install

`ind` is a single binary with nothing else to install. It needs an instance that serves
MCP, which is the default.

### Download a binary

Each [release](https://github.com/useindelible/indelible/releases/latest) has one
archive per system, each with a `.sha256` checksum file beside it:

| System                                       | File                                    |
| -------------------------------------------- | --------------------------------------- |
| Linux, x86-64 (Intel or AMD)                 | `ind-x86_64-unknown-linux-musl.tar.gz`  |
| Linux, ARM64 (Raspberry Pi 4 or 5, Graviton) | `ind-aarch64-unknown-linux-musl.tar.gz` |
| macOS, Apple silicon                         | `ind-aarch64-apple-darwin.tar.gz`       |
| macOS, Intel                                 | `ind-x86_64-apple-darwin.tar.gz`        |
| Windows, x86-64                              | `ind-x86_64-pc-windows-msvc.zip`        |

`uname -m` prints `x86_64` or `aarch64` (`arm64` on a Mac) if you are unsure which one
you need. The Linux binaries are statically linked, so the same file runs on any
distribution, old or new, glibc or musl (Alpine). They need only the system's CA
certificates to check the instance's HTTPS certificate; a minimal container image may
lack them until you install its `ca-certificates` package.

On Linux or macOS, download the archive and its checksum, check it, and put `ind` on
your `PATH`:

```bash
file=ind-x86_64-unknown-linux-musl.tar.gz   # the file for your system
base=https://github.com/useindelible/indelible/releases/latest/download
curl -fL --remote-name-all "$base/$file" "$base/$file.sha256"
sha256sum -c "$file.sha256"                 # on macOS: shasum -a 256 -c "$file.sha256"
tar -xzf "$file"
sudo install -m 755 "${file%.tar.gz}/ind" /usr/local/bin/ind
ind --version
```

Without `sudo`, copy `ind` to `~/.local/bin` instead and make sure that folder is on your
`PATH`.

On Windows, download the `.zip` and its `.sha256` from the release, then in PowerShell
check the archive and unpack it:

```powershell
$file = "ind-x86_64-pc-windows-msvc.zip"
(Get-FileHash $file -Algorithm SHA256).Hash -eq (Get-Content "$file.sha256").Split(" ")[0]
Expand-Archive $file -DestinationPath .
```

The check must print `True`. Then move `ind-x86_64-pc-windows-msvc\ind.exe` to a folder
on your `PATH`.

#### macOS: "Apple could not verify ind"

The macOS binaries are not signed with an Apple Developer ID. A file downloaded with a
browser is marked as quarantined, and macOS refuses to run an unsigned binary that
carries the mark. `curl`, as above, does not add it. If macOS stops `ind`, clear the
mark once:

```bash
xattr -d com.apple.quarantine /usr/local/bin/ind
```

### Build from source

With a current stable Rust (Cargo says so if yours is too old):

```bash
cargo install --locked --git https://github.com/useindelible/indelible ind-cli
```

## Sign in

Create a token under **Preferences → Developer**, then:

```bash
ind login https://read.example.com
```

`ind` asks for the token, checks it against the instance, and remembers both: the
address in a small config file, the token in your system keychain. `ind status` shows
which instance is in use and whether the token can read or also change the library.
`ind logout` forgets both.

In a script, a CI job, or on a server with no keychain service, set the two environment
variables instead. They take precedence over what `ind login` stored:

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
