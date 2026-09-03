# CONSUMER.md — what teammates do to use the shared indexes

ijsi-desktop is the producer side: it generates and uploads the indexes and lands an
`intellij.yaml` in each repo. This page is the consumer side — what a teammate needs so their
JetBrains IDE actually downloads the prebuilt index instead of re-analysing the project.

## One-time setup per teammate

1. **A compatible IDE build.** Shared index chunks are tied to the IDE build that generated
   them (the producer's `product-info.json` is part of the re-index fingerprint, so a producer
   IDE update regenerates everything). Teammates should run the same major IDE version the
   producer machine runs — check the producer's Health page ("Selected for indexing") or
   `ijsi check` for the exact build.
2. **The Shared Project Indexes plugin.** Bundled with IntelliJ-family Ultimate-tier IDEs
   (PhpStorm included); verify it is enabled under Settings, Plugins, Installed.
3. **Network reach to the bucket.** The IDE downloads from the public base URL shown on the
   MinIO page / `ijsi s3 status`. On an internal MinIO that means office network or VPN.
4. **Pull the repo after the `intellij.yaml` PR merges.** The committed file carries the
   `sharedIndex` URL and a `consents` section, so the IDE does not prompt each person.

## What a teammate sees

On opening the project (or after a large update), the IDE reports "downloading shared indexes"
instead of a long local indexing pass. Sources changed since the index was generated are
indexed locally on top — that is expected and fast.

## Troubleshooting

- **Still indexing everything locally?** Check Help, Show Log and search for `shared-index`.
  A 404 usually means the base URL in `intellij.yaml` does not match the bucket layout; an
  incompatible-version line means the IDE build differs too much from the producer's.
- **URL unreachable?** Confirm VPN/office network and that the bucket has anonymous download
  (the producer's MinIO page shows readiness).
- **Stale index?** The producer re-indexes when `composer.lock` or tracked sources change; if
  a repo looks stale, run a refresh on the producer machine (or wait for the scheduled run).

## Security note

Shared indexes expose symbol names, file paths, and code structure to anyone who can reach
the bucket. Keep the MinIO endpoint on the internal network, and prefer an object-key prefix
so only the index tree is public — the app warns when a setup makes a whole bucket listable.
