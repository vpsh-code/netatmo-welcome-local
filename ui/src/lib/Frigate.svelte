<script>
  import { app } from './store.svelte.js';
  import split from '../../../src/frigate-enhanced.yaml.in?raw';
  let { cam } = $props();
  let copied = $state('');

  const host = $derived(app.host || 'HOST_IP');
  const rtsp = $derived(app.ports ? app.ports.rtsp : 8554);
  const original = $derived(`rtsp://${host}:${rtsp}/${cam.name}_local`);
  const enhanced = $derived(`rtsp://${host}:${rtsp}/${cam.name}_enhanced`);
  const sources = $derived(cam.enhanced ? split.trimEnd().replaceAll('{url}', enhanced) : `      - ${original}`);

  const yaml = $derived(`go2rtc:
  streams:
    ${cam.name}:
${sources}

cameras:
  ${cam.name}:
    ffmpeg:${cam.enhanced ? '\n      output_args:\n        record: preset-record-generic-audio-copy' : ''}
      inputs:
        - path: rtsp://127.0.0.1:8554/${cam.name}
          input_args: preset-rtsp-restream
          roles:
            - detect
            - record
    # Original audio only: ${original}`);

  async function copy(text, label) {
    try { await navigator.clipboard.writeText(text); copied = label; setTimeout(() => (copied = ''), 1500); } catch {}
  }
</script>

<div class="wrap">
  <p class="quiet">Streams served by this computer ({host})</p>
  <div class="line"><code>{original}</code><button onclick={() => copy(original, 'o')}>{copied === 'o' ? 'Copied' : 'Copy'}</button></div>
  {#if cam.enhanced}
    <div class="line"><code>{enhanced}</code><button onclick={() => copy(enhanced, 'e')}>{copied === 'e' ? 'Copied' : 'Copy'}</button></div>
  {/if}
  <p class="quiet">Frigate config</p>
  <pre>{yaml}</pre>
  <button class="copy" onclick={() => copy(yaml, 'y')}>{copied === 'y' ? 'Copied' : 'Copy config'}</button>
  <p class="warn">These addresses only work from this computer. Frigate on another machine cannot connect until network sharing is added.</p>
</div>

<style>
  .wrap { display: grid; gap: 10px; margin-top: 12px; }
  .quiet { color: var(--muted); margin: 6px 0 0; font-size: .9rem; }
  .line { display: flex; gap: 10px; align-items: center; justify-content: space-between; }
  code, pre { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: .85rem; overflow-x: auto; }
  pre { background: var(--bg); border-radius: 12px; padding: 14px; margin: 0; }
  button { border: 0; background: var(--bg); border-radius: 999px; padding: 6px 14px; }
  .copy { justify-self: start; }
  .warn { color: var(--warn); margin: 4px 0 0; font-size: .9rem; }
</style>
