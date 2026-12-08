<div class="pe-hero">
<div class="pe-hero-copy">
<div class="pe-brand"><img src="assets/mark.svg" alt=""> patch-engine</div>
<div class="pe-eyebrow">Mac app patching for Jamf fleets</div>
<h1>Keep every Mac app current. Give root almost nothing.</h1>
<p class="pe-lede">A signed catalog, a tiny root helper, swiftDialog deferrals and a Jamf-native status feed. One binary, one policy, one audit trail.</p>
<div class="pe-actions">
<a class="pe-button" href="quickstart.html">Quickstart &rarr;</a>
<a class="pe-button pe-button-ghost" href="https://github.com/HelloWorld-PC/patch-engine">GitHub</a>
<a class="pe-button pe-button-ghost" href="security-model.html">Security model</a>
</div>
<div class="pe-badges">
<a href="https://github.com/HelloWorld-PC/patch-engine/actions/workflows/ci.yml"><img src="https://github.com/HelloWorld-PC/patch-engine/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/HelloWorld-PC/patch-engine/actions/workflows/docs.yml"><img src="https://github.com/HelloWorld-PC/patch-engine/actions/workflows/docs.yml/badge.svg" alt="Docs"></a>
<a href="https://github.com/HelloWorld-PC/patch-engine/blob/main/LICENSE-MIT"><img src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue.svg" alt="MIT OR Apache-2.0"></a>
<img src="https://img.shields.io/badge/version-0.0.1%20%E2%86%92%20v0.1-0ea5e9" alt="0.0.1 targeting v0.1">
</div>
</div>
<div class="pe-terminal" aria-label="patch-engine plan output">
<div class="pe-terminal-bar"><span class="pe-dot"></span><span class="pe-dot"></span><span class="pe-dot"></span><span class="pe-terminal-title">patch-engine plan</span></div>
<pre class="pe-terminal-body"><span class="pe-dim">$</span> patch-engine plan --catalog catalog/catalog.json
<span class="pe-dim">state:</span> ~/Library/Application Support/patch-engine/state.json
<span class="pe-dim">policy:</span> 3 deferrals · 5 day deadline · 300s countdown
<span class="pe-dim">console:</span> marios
<br>
Slack          4.53.292   &rarr; 4.53.304    <span class="pe-good">install silently (not running)</span>
Claude         18.35363.2 &rarr; 18.57950.0  <span class="pe-warn">prompt (3 deferrals left)</span>
Chrome         158.0.8127 &rarr; 159.0.8154  <span class="pe-good">install silently (not running)</span>
Brave Browser  200.62     &rarr; 200.62      up to date
<br>
<span class="pe-dim">$</span> patch-engine run
<span class="pe-good">[swiftDialog]</span> Update now · Defer 1 hour · 4 hours · Tomorrow
</pre>
</div>
</div>

<div class="pe-grid">
<div class="pe-card"><div class="pe-icon">&#10003;</div><h3>Signed catalog</h3><p>Ed25519 manifests, per-arch URLs, Team IDs and optional SHA-256. Release builds embed a protected key, not the dev key.</p></div>
<div class="pe-card"><div class="pe-icon">&#9679;</div><h3>Tiny root helper</h3><p>The engine runs as the user. The helper only installs from its root-owned staging path, after re-checking the signature and Team ID itself.</p></div>
<div class="pe-card"><div class="pe-icon">&#8987;</div><h3>Deferrals that stick</h3><p>Three deferrals, a five-day deadline and a five-minute countdown. State is atomic, so a failed run never loses a deferral.</p></div>
<div class="pe-card"><div class="pe-icon">&#9881;</div><h3>Jamf-native</h3><p><code>status --json</code> feeds Extension Attributes without network calls. A managed profile carries policy, allowed apps and the catalog URL.</p></div>
<div class="pe-card"><div class="pe-icon">&#8962;</div><h3>No-root mode</h3><p><code>--user-mode</code> installs dmg and zip apps into <code>~/Applications</code> with no helper. Pkg-only apps are reported, never faked.</p></div>
<div class="pe-card"><div class="pe-icon">&#9998;</div><h3>SwiftDialog UX</h3><p>One prompt for all pending apps, a real defer menu, Cmd+Q as a deferral, and silent installs with a banner when nothing is running.</p></div>
</div>

<div class="pe-section-title">How it works</div>
<div class="pe-flow">
<div class="pe-flow-step">Jamf or login<span>pkg + profile</span></div>
<div class="pe-flow-arrow">&darr;</div>
<div class="pe-flow-step">patch-engine<span>runs as the user</span></div>
<div class="pe-flow-arrow">&darr;</div>
<div class="pe-flow-step">Plan / prompt<span>defer or update</span></div>
<div class="pe-flow-arrow">&darr;</div>
<div class="pe-flow-step">Helper<span>verifies as root</span></div>
<div class="pe-flow-arrow">&darr;</div>
<div class="pe-flow-step">App updated<span>state + EA</span></div>
</div>

<div class="pe-section-title">Get started</div>
<div class="pe-tabs" data-pe-tabs>
<div class="pe-tab-buttons"><button type="button" class="pe-tab-button" data-pe-tab="source">Build from source</button><button type="button" class="pe-tab-button" data-pe-tab="jamf">Jamf pkg</button><button type="button" class="pe-tab-button" data-pe-tab="noroot">No-root</button></div>
<div class="pe-tab-panel" data-pe-panel="source"><pre><code class="language-sh">git clone https://github.com/HelloWorld-PC/patch-engine
cd patch-engine
cargo build -p patch-engine -p patch-engine-helper
<br>
# Debug build: accepts the committed dev key with --catalog-key.
./target/debug/patch-engine plan \
  --catalog catalog/catalog.json \
  --catalog-key catalog/catalog.pub</code></pre></div>
<div class="pe-tab-panel" data-pe-panel="jamf"><pre><code class="language-sh">PATCH_ENGINE_CATALOG_PUBKEY="$(cat catalog/catalog.pub)" \
  cargo build --release -p patch-engine -p patch-engine-helper
packaging/build-pkg.sh 0.0.1
<br>
# Deliver the pkg and the com.helloworldpc.patch-engine profile.
/usr/local/bin/patch-engine status --json</code></pre></div>
<div class="pe-tab-panel" data-pe-panel="noroot"><pre><code class="language-sh">./target/debug/patch-engine install chrome --user-mode \
  --catalog catalog/catalog.json --catalog-key catalog/catalog.pub
<br>
./target/debug/patch-engine plan --user-mode \
  --catalog catalog/catalog.json --catalog-key catalog/catalog.pub</code></pre></div>
</div>

<div class="pe-section-title">Who it's for</div>
<div class="pe-grid">
<div class="pe-card"><h3>Mac admins</h3><p>Deploy the pkg, set a profile, read the EAs. Prompting, deferrals and deadlines are handled without a custom script per app.</p></div>
<div class="pe-card"><h3>Security and compliance</h3><p>One signed catalog and one small root surface. The helper re-verifies every artifact; a tampered catalog or wrong Team ID is refused.</p></div>
<div class="pe-card"><h3>Developers and single Macs</h3><p>No helper required. <code>plan</code> shows the decision, <code>--user-mode</code> installs dmg and zip apps into your home.</p></div>
</div>

<div class="pe-section-title">Where next</div>
<div class="pe-next">
<a href="quickstart.html"><strong>Quickstart</strong><span>Install to first plan in five minutes.</span></a>
<a href="cli-usage.html"><strong>CLI reference</strong><span>check, plan, run, status, install and catalog.</span></a>
<a href="catalog-format.html"><strong>Catalog format</strong><span>TOML fields, version sources and signing.</span></a>
<a href="deploying-with-jamf.html"><strong>Jamf deployment</strong><span>Pkg, launchd, profile and Extension Attributes.</span></a>
<a href="no-root.html"><strong>No-root mode</strong><span>What works without the helper, and what does not.</span></a>
<a href="troubleshooting.html"><strong>Troubleshooting</strong><span>Catalog, swiftDialog, helper and EA failures.</span></a>
</div>

<div class="pe-note"><strong>Early status.</strong> This is 0.0.1, targeting v0.1. The full 15-app catalog, <code>check</code>/<code>plan</code>/<code>run</code>, <code>status --json</code>, the managed profile and the Jamf pkg work. Python/Node special handling, the signed release and the two-Mac pilot are next. Safari is intentionally not in the catalog; it updates with macOS.</div>

<div class="pe-footer">MIT OR Apache-2.0 · Rust · Docs generated with mdBook.</div>
