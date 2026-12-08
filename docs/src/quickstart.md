# Quickstart

About five minutes from a clone to your first `plan`.

## 1. Get the binary

<div class="pe-tabs" data-pe-tabs>
  <div class="pe-tab-buttons">
    <button type="button" class="pe-tab-button" data-pe-tab="source">From source</button>
    <button type="button" class="pe-tab-button" data-pe-tab="pkg">Jamf pkg</button>
    <button type="button" class="pe-tab-button" data-pe-tab="noroot">No helper</button>
  </div>
  <div class="pe-tab-panel" data-pe-panel="source">
<pre><code class="language-sh">git clone https://github.com/HelloWorld-PC/patch-engine
cd patch-engine
cargo build -p patch-engine -p patch-engine-helper
BIN=./target/debug/patch-engine</code></pre>
  </div>
  <div class="pe-tab-panel" data-pe-panel="pkg">
<pre><code class="language-sh">PATCH_ENGINE_CATALOG_PUBKEY="$(cat catalog/catalog.pub)" \
  cargo build --release -p patch-engine -p patch-engine-helper
packaging/build-pkg.sh 0.0.1
# install patch-engine-0.0.1.pkg, then deliver the managed profile
BIN=/usr/local/bin/patch-engine</code></pre>
  </div>
  <div class="pe-tab-panel" data-pe-panel="noroot">
<pre><code class="language-sh">cargo build -p patch-engine -p patch-engine-helper
BIN=./target/debug/patch-engine
# no helper install needed; use --user-mode below</code></pre>
  </div>
</div>

The rest of the page uses `$BIN` from the tab you chose. A source/debug build
takes `--catalog-key`; a pkg built with the key embedded takes `--catalog` but
not `--catalog-key`.

## 2. Verify the signed catalog

```sh
"$BIN" catalog verify catalog/catalog.json --key catalog/catalog.pub
```

```text
ok: 14 apps, schema version 1
```

Debug builds can use the committed key with `--catalog-key catalog/catalog.pub`.
Release builds embed the protected key at build time.

## 3. See the decision

```sh
"$BIN" plan --catalog catalog/catalog.json --catalog-key catalog/catalog.pub
```

```text
state: /Users/you/Library/Application Support/patch-engine/state.json
policy: 3 deferrals, 5 day deadline, 300s countdown, quiet 19:00-8:00
console: you

Slack          4.53.292   → 4.53.304    install silently (not running)
Claude         18.35363.2 → 18.57950.0  prompt (3 deferrals left)
Cursor         not installed → 3.33.34  install silently (not running)
```

`plan` is read-only. It does not prompt, download, install or write state. A
pkg install can use the profile `catalog_url` instead of the flags.

## 4. Run it

With the helper and `/Applications`:

```sh
"$BIN" install slack --catalog catalog/catalog.json --catalog-key catalog/catalog.pub
"$BIN" run --catalog catalog/catalog.json --catalog-key catalog/catalog.pub
```

Without the helper, into `~/Applications`:

```sh
"$BIN" install chrome --user-mode \
  --catalog catalog/catalog.json --catalog-key catalog/catalog.pub
"$BIN" run --user-mode \
  --catalog catalog/catalog.json --catalog-key catalog/catalog.pub
```

`run` prompts only when a blocking app is open. Closed apps install silently;
quiet hours and Focus suppress prompts but not silent installs.

## 5. Read the result

```sh
"$BIN" status --json
```

The state file is `~/Library/Application Support/patch-engine/state.json`. Jamf
Extension Attributes read the same JSON; see [Deploying with Jamf](deploying-with-jamf.md).

## Where next

- [CLI usage](cli-usage.md) for every flag and exit code.
- [Catalog format](catalog-format.md) to add an app.
- [No-root mode](no-root.md) for the helper-free path.
- [Troubleshooting](troubleshooting.md) when a prompt, signature or EA is wrong.
