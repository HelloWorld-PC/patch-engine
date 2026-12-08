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
cargo build --release -p patch-engine -p patch-engine-helper
</code></pre>
  </div>
  <div class="pe-tab-panel" data-pe-panel="pkg">
<pre><code class="language-sh">cargo build --release -p patch-engine -p patch-engine-helper
packaging/build-pkg.sh 0.1.0
# install patch-engine-0.1.0.pkg, then deliver the managed profile
</code></pre>
  </div>
  <div class="pe-tab-panel" data-pe-panel="noroot">
<pre><code class="language-sh">cargo build --release -p patch-engine -p patch-engine-helper
# no helper install needed; use --user-mode below
</code></pre>
  </div>
</div>

## 2. Verify the signed catalog

```sh
patch-engine catalog verify catalog/catalog.json --key catalog/catalog.pub
```

```text
ok: 14 apps, schema version 1
```

Debug builds can use the committed key with `--catalog-key catalog/catalog.pub`.
Release builds embed the protected key at build time.

## 3. See the decision

```sh
patch-engine plan --catalog catalog/catalog.json --catalog-key catalog/catalog.pub
```

```text
state: /Users/you/Library/Application Support/patch-engine/state.json
policy: 3 deferrals, 5 day deadline, 300s countdown, quiet 19:00-8:00
console: you

Slack          4.53.292   → 4.53.304    install silently (not running)
Claude         18.35363.2 → 18.57950.0  prompt (3 deferrals left)
Cursor         not installed → 3.33.34  install silently (not running)
```

`plan` is read-only. It does not prompt, download, install or write state.

## 4. Run it

With the helper and `/Applications`:

```sh
patch-engine install slack
patch-engine run
```

Without the helper, into `~/Applications`:

```sh
patch-engine install chrome --user-mode \
  --catalog catalog/catalog.json --catalog-key catalog/catalog.pub
patch-engine run --user-mode \
  --catalog catalog/catalog.json --catalog-key catalog/catalog.pub
```

`run` prompts only when a blocking app is open. Closed apps install silently;
quiet hours and Focus suppress prompts but not silent installs.

## 5. Read the result

```sh
patch-engine status --json
```

The state file is `~/Library/Application Support/patch-engine/state.json`. Jamf
Extension Attributes read the same JSON; see [Deploying with Jamf](deploying-with-jamf.md).

## Where next

- [CLI usage](cli-usage.md) for every flag and exit code.
- [Catalog format](catalog-format.md) to add an app.
- [No-root mode](no-root.md) for the helper-free path.
- [Troubleshooting](troubleshooting.md) when a prompt, signature or EA is wrong.
