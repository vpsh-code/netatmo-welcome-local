<script>
  import { onMount, onDestroy } from 'svelte';

  // Instant A/B: every source plays at once, only one is audible. Same volume for all of them, so a
  // switch changes nothing but the processing. Each stream starts on its own, so they are close to
  // each other in time but not sample-aligned.
  let { port, sources } = $props();   // sources: [{ key, label, stream }]
  let active = $state(0);
  let volume = $state(1);
  const videos = [];
  let timer;

  const url = (stream) => `http://127.0.0.1:${port}/api/stream.mp4?src=${encodeURIComponent(stream)}`;
  function toLiveEdge(v) {
    try {
      if (v.buffered.length) {
        const end = v.buffered.end(v.buffered.length - 1);
        if (end - v.currentTime > 1.0) v.currentTime = end - 0.15;
      }
    } catch {}
  }
  function apply() {
    videos.forEach((v, i) => { if (v) { v.muted = i !== active; v.volume = volume; } });
  }
  $effect(() => { active; volume; apply(); });
  onMount(() => { timer = setInterval(() => videos.forEach((v) => v && toLiveEdge(v)), 4000); });
  onDestroy(() => clearInterval(timer));
  function key(e) {
    const i = Number(e.key) - 1;
    if (i >= 0 && i < sources.length) active = i;
  }
</script>

<svelte:window onkeydown={key} />
<div class="ab">
  <div class="stage">
    {#each sources as s, i}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video bind:this={videos[i]} src={url(s.stream)} autoplay playsinline muted={i !== active}
        class:show={i === active} onloadeddata={(e) => toLiveEdge(e.currentTarget)}></video>
    {/each}
  </div>
  <div class="row" role="group" aria-label="Listen to">
    {#each sources as s, i}
      <button class:on={i === active} onclick={() => (active = i)}>{i + 1} · {s.label}</button>
    {/each}
    <label class="vol">Volume <input type="range" min="0" max="1" step="0.05" bind:value={volume} /></label>
  </div>
</div>

<style>
  .ab { display: grid; gap: 10px; }
  .stage { position: relative; aspect-ratio: 16 / 9; background: #000; border-radius: var(--radius); overflow: hidden; box-shadow: var(--shadow); }
  video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; opacity: 0; }
  video.show { opacity: 1; }
  .row { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .row button { border: 0; background: var(--card); box-shadow: var(--shadow); padding: 8px 16px; border-radius: 999px; }
  .row .on { background: var(--accent); color: var(--accent-ink); font-weight: 600; }
  .vol { margin-left: auto; color: var(--muted); font-size: .85rem; display: flex; gap: 8px; align-items: center; }
</style>
