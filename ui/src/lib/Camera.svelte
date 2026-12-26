<script>
  import { app, go, friendly, loadHost, refresh } from './store.svelte.js';
  import { api } from './api.js';
  import Network from './Network.svelte';
  import Light from './Light.svelte';
  import Frigate from './Frigate.svelte';
  import Apple from './Apple.svelte';
  import { onMount } from 'svelte';

  let { id } = $props();
  const cam = $derived(app.cameras.find((c) => c.name === id));
  let mode = $state('enhanced');
  const effective = $derived(mode === 'enhanced' && cam?.enhanced ? 'enhanced' : 'original');
  let starting = $state(true);
  const stream = $derived(id + (effective === 'enhanced' ? '_enhanced' : '_local'));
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
  <div class="player">
    {#key stream}
      {#if ready}<iframe title="Live view" {src} allow="autoplay; fullscreen" onload={() => setTimeout(() => (starting = false), 1500)}></iframe>{/if}
      {#if starting}<span class="starting" role="status" aria-label="Starting"></span>{/if}
    {/key}
  </div>
  {/if}

  <div class="bar">
    <div class="seg" role="group" aria-label="Audio">
      {#if cam.enhanced}
        <button class:on={effective === 'enhanced'} onclick={() => { starting = true; mode = 'enhanced'; }}>Enhanced</button>
      {/if}
      <button class:on={effective === 'original'} onclick={() => { starting = true; mode = 'original'; }}>Original</button>
    </div>
    <Light name={cam.name} />
  </div>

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
  .small { font-size: .85rem; }
  .err { color: var(--bad); margin: 0; }
</style>
