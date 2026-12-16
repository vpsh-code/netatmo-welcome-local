<script>
  import { app, go, friendly, loadHost, refresh } from './store.svelte.js';
  import { api } from './api.js';
  import Network from './Network.svelte';
  import Light from './Light.svelte';
  import Frigate from './Frigate.svelte';
  import Apple from './Apple.svelte';
  import Natural from './Natural.svelte';
  import Compare from './Compare.svelte';
  import { onMount } from 'svelte';

  let { id } = $props();
  const cam = $derived(app.cameras.find((c) => c.name === id));
  // Ambient (our own camera self-noise cancellation) is the one to evaluate when it exists; Voice Focus is the DeepFilterNet voice filter.
  let mode = $state('');
  let removed = $state(false);       // diagnostic: hear only what the chosen filter takes out
  let compare = $state(false);
  const want = $derived(mode || (cam?.natural ? 'natural' : cam?.enhanced ? 'enhanced' : 'original'));
  const effective = $derived(
    want === 'natural' && cam?.natural ? (removed ? 'removed' : 'natural')
    : want === 'enhanced' && cam?.enhanced ? (removed && cam?.enhanced_removed ? 'enhanced_removed' : 'enhanced') : 'original');
  let starting = $state(true);
  const SUFFIX = { natural: '_natural', removed: '_natural_removed', enhanced: '_enhanced', enhanced_removed: '_enhanced_removed', original: '_local' };
  const stream = $derived(id + SUFFIX[effective]);
  const sources = $derived([
    // A/B plays over MP4, which carries AAC, not the camera's Opus. With Natural on, Original is the same path
    // with the filter bypassed, so both have the same delay, codec and gain.
    { key: 'original', label: 'Original', stream: id + (cam?.natural ? '_natural_original' : '_local') },
    ...(cam?.natural ? [{ key: 'natural', label: 'Ambient', stream: id + '_natural' }, { key: 'removed', label: 'Removed noise', stream: id + '_natural_removed' }] : []),
    ...(cam?.enhanced ? [{ key: 'enhanced', label: 'Voice Focus', stream: id + '_enhanced' }] : []),
    ...(cam?.enhanced_removed ? [{ key: 'enhanced_removed', label: 'Voice Focus removed', stream: id + '_enhanced_removed' }] : []),
  ]);
  const src = $derived(app.ports
    ? `http://127.0.0.1:${app.ports.api}/stream.html?src=${encodeURIComponent(stream)}&mode=webrtc,mse&media=video%2Baudio`
    : '');
  let reach = $state(null);          // null while checking
  let confirmRemove = $state(false);
  let problem = $state('');
  async function check() {
    reach = null;
    try { reach = await api('/api/reach', { name: id }); } catch { reach = { reachable: true }; }
  }
  let offerForce = $state(false);
  let releasing = $state(false);
  async function remove(force = false) {
    if (!confirmRemove) { confirmRemove = true; return; }
    releasing = true; problem = '';
    try { await api('/api/remove', { name: id, force }); await refresh(); go('home'); }
    catch (e) { if (/did not answer/i.test(e.message)) offerForce = true; else problem = e.message; }
    finally { releasing = false; }
  }
  let ready = $state(false);
  let stalled = $state(false);
  // Confirm real video is flowing before showing the player. This also starts the camera
  // session and audio filter, so the first view is not black.
  async function start() {
    ready = false; stalled = false;
    try { const r = await api('/api/verify', { name: id }); if (r.video?.frames > 0) ready = true; else stalled = true; }
    catch { stalled = true; }
  }
  onMount(() => { loadHost(); check(); start(); });
</script>

<button class="back" onclick={() => go('home')}>← Cameras</button>

{#if !cam}
  <p class="quiet">This camera is no longer configured.</p>
{:else}
  <h1>{friendly(cam.name)}</h1>

  {#if reach && !reach.reachable}
    <section class="lost">
      <h2>Not answering</h2>
      <p class="quiet">The camera is not responding at {reach.ip}.</p>
      <ol>
        <li>Check the camera has power.</li>
        <li>Wiggle or replug the network cable, or move it closer to Wi-Fi.</li>
        <li>Still nothing? Set it up again.</li>
      </ol>
      <Network host={app.host} camera={reach.ip} srtp={app.ports?.srtp} port={reach.port} />
      <div class="actions">
        <button class="primary" onclick={() => go('add')}>Find my camera</button>
        <button class="plain" onclick={check}>Check again</button>
        {#if offerForce}
          <button class="plain danger" disabled={releasing} onclick={() => remove(true)}>Remove anyway</button>
        {:else}
          <button class="plain danger" disabled={releasing} onclick={() => remove()}>{confirmRemove ? 'Tap again to release' : 'Release'}</button>
        {/if}
      </div>
      {#if offerForce}
        <p class="quiet small">The camera did not answer. If you reset it yourself, or it is gone, remove it here anyway.</p>
      {:else if confirmRemove}
        <p class="quiet small">Releasing frees the camera for another computer or app. It must be on.</p>
      {/if}
      {#if problem}<p class="err" role="alert">{problem}</p>{/if}
    </section>
  {:else if stalled}
    <section class="lost">
      <h2>No video yet</h2>
      <ol>
        <li>Turn the camera right side up.</li>
        <li>Check it has power.</li>
        <li>Wait a few seconds, then check again.</li>
      </ol>
      <div class="actions"><button class="primary" onclick={() => { check(); start(); }}>Check again</button></div>
    </section>
  {:else}
  {#if compare && app.ports}
    <Compare port={app.ports.api} {sources} />
  {:else}
  <div class="player">
    {#key stream}
      {#if ready}<iframe title="Live view" {src} allow="autoplay; fullscreen" onload={() => setTimeout(() => (starting = false), 1500)}></iframe>{/if}
      {#if starting}<span class="starting" role="status" aria-label="Starting"></span>{/if}
    {/key}
  </div>
  {/if}
  {/if}

  <div class="bar">
    <div class="seg" role="group" aria-label="Audio">
      <button class:on={!compare && want === 'original'} onclick={() => { starting = true; compare = false; mode = 'original'; }}>Original</button>
      {#if cam.natural}
        <button class:on={!compare && want === 'natural'} onclick={() => { starting = true; compare = false; mode = 'natural'; }}>Ambient</button>
      {/if}
      {#if cam.enhanced}
        <button class:on={!compare && want === 'enhanced'} onclick={() => { starting = true; compare = false; mode = 'enhanced'; }}>Voice Focus</button>
      {/if}
    </div>
    <Light name={cam.name} />
  </div>
  {#if cam.natural}
    <div class="bar tools">
      <button class="plain" class:on={compare} onclick={() => { compare = !compare; starting = true; }}>{compare ? 'Close A/B' : 'A/B compare'}</button>
      {#if want !== 'original'}
        <label class="check" title="Diagnostic: plays only the sound the chosen filter takes out">
          <input type="checkbox" bind:checked={removed} disabled={compare || (want === 'enhanced' && !cam.enhanced_removed)} /> Hear what is removed
        </label>
      {/if}
    </div>
    {#if want === 'natural'}<Natural name={cam.name} />{/if}
  {/if}

  <details>
    <summary>Frigate</summary>
    <Frigate {cam} />
  </details>
  <details>
    <summary>Apple Home</summary>
    <Apple {cam} />
  </details>
{/if}

<style>
  .back { background: none; border: 0; color: var(--accent); padding: 6px 0; font-size: 1rem; }
  h1 { margin: 6px 0 16px; font-size: 2rem; letter-spacing: -.02em; }
  .quiet { color: var(--muted); }
  .player { aspect-ratio: 16 / 9; background: #000; border-radius: var(--radius); overflow: hidden; box-shadow: var(--shadow); }
  .player { position: relative; }
  .starting { position: absolute; left: 50%; top: 50%; width: 26px; height: 26px; margin: -13px 0 0 -13px; border-radius: 50%; border: 2px solid #ffffff33; border-top-color: #ffffffcc; animation: spin .9s linear infinite; pointer-events: none; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .starting { animation: none; } }
  iframe { width: 100%; height: 100%; border: 0; display: block; }
  .bar { display: flex; flex-wrap: wrap; gap: 16px; align-items: center; justify-content: space-between; margin: 18px 0; }
  .seg { display: inline-flex; background: var(--card); border-radius: 999px; padding: 3px; box-shadow: var(--shadow); }
  .seg button { border: 0; background: none; padding: 8px 18px; border-radius: 999px; }
  .seg .on { background: var(--accent); color: var(--accent-ink); font-weight: 600; }
  details { background: var(--card); border-radius: 18px; box-shadow: var(--shadow); padding: 16px 20px; margin: 12px 0; }
  summary { cursor: pointer; font-weight: 600; }
  .lost { background: var(--card); border-radius: var(--radius); box-shadow: var(--shadow); padding: 24px; display: grid; gap: 12px; }
  .lost h2 { margin: 0; }
  .lost ol { margin: 0; padding-left: 20px; color: var(--muted); display: grid; gap: 4px; }
  .actions { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }
  .primary { background: var(--accent); color: var(--accent-ink); border: 0; border-radius: 999px; padding: 12px 22px; font-weight: 600; }
  .plain { background: none; border: 0; color: var(--accent); padding: 8px; }
  .danger { color: var(--bad); }
  .tools { margin: 0 0 4px; }
  .check { color: var(--muted); font-size: .9rem; display: inline-flex; gap: 8px; align-items: center; }
  .plain.on { font-weight: 600; }
  .small { font-size: .85rem; }
  .err { color: var(--bad); margin: 0; }
</style>
