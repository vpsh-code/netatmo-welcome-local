<script>
  import { onMount, onDestroy } from 'svelte';
  import { api } from './api.js';

  let { name, active = false } = $props();
  let s = $state(null);            // this camera's learner status, as the engine wrote it
  let err = $state('');
  let now = $state(Date.now() / 1000);
  let confirm = $state('');
  let busy = $state(false);
  let timer;
  const live = $state([]);         // points seen while this page is open: [t, samples_used, confidence]

  async function poll() {
    try {
      const all = await api('/api/natural', {});
      s = all.cameras?.[name] ?? null;
      now = Date.now() / 1000;
      if (s && !s.waiting) {
        live.push([now, s.samples_used, s.confidence]);
        if (live.length > 400) live.shift();
      }
      err = '';
    } catch (e) { err = e.message; }
  }
  onMount(() => { poll(); timer = setInterval(poll, 3000); });
  onDestroy(() => clearInterval(timer));

  async function command(c) {
    if (confirm !== c) { confirm = c; return; }
    confirm = ''; busy = true;
    try { await api('/api/natural/command', { name, command: c }); await new Promise((r) => setTimeout(r, 1500)); await poll(); }
    catch (e) { err = e.message; }
    finally { busy = false; }
  }

  const dur = (sec) => {
    sec = Math.max(0, Math.round(sec));
    const d = Math.floor(sec / 86400), h = Math.floor((sec % 86400) / 3600), m = Math.floor((sec % 3600) / 60);
    return d ? `${d} d ${h} h` : h ? `${h} h ${m} min` : m ? `${m} min` : `${sec} s`;
  };
  const million = (n) => (n / 1e6 >= 100 ? (n / 1e6).toFixed(0) : (n / 1e6).toFixed(1)) + ' M';
  const MATURITY = {
    starting: 'Just started',
    provisional: 'Getting to know this camera',
    learning: 'Learning',
    established: 'Established',
    mature: 'Mature',
  };
  const ready = $derived(s && !s.waiting);
  const elapsed = $derived(ready ? now - s.created : 0);
  const stale = $derived(ready && s.status_age_s != null && s.status_age_s > 30);
  const bands = ['<125', '125', '250', '500', '1k', '2k', '3.5k', '5.5k Hz'];
  const supp = $derived(ready ? s.suppression_db_est : []);
  const maxSupp = 25;

  // Improvement chart: confidence over time, from saved history plus what this page has seen.
  const series = $derived.by(() => {
    if (!ready) return [];
    const pts = (s.history || []).map((h) => [h[0], h[1]]);
    pts.push([now, s.confidence]);
    return pts;
  });
  const path = $derived.by(() => {
    if (series.length < 2) return '';
    const t0 = series[0][0], t1 = series[series.length - 1][0] || t0 + 1;
    const span = Math.max(t1 - t0, 60);
    return series.map(([t, c], i) => `${i ? 'L' : 'M'}${(((t - t0) / span) * 296 + 2).toFixed(1)},${(58 - c * 54).toFixed(1)}`).join(' ');
  });
  const sinceLast = $derived(ready && s.last_checkpoint ? now - s.last_checkpoint : null);
  const nightWindow = $derived(ready ? s.days?.slice().sort((a, b) => b.day - a.day)[0] : null);
</script>

<section class="natural" aria-label="Ambient: camera noise learning">
  <div class="head">
    <h2>Ambient: camera noise learning</h2>
    {#if ready}
      <span class="chip" class:warn={stale}>{stale ? 'No recent update' : MATURITY[s.maturity] ?? s.maturity}</span>
    {/if}
  </div>
  {#if err}<p class="err" role="alert">{err}</p>{/if}

  {#if !ready}
    <p class="quiet">Waiting for the first audio. This camera starts learning as soon as its stream runs.</p>
  {:else}
    <div class="grid">
      <div><b>{(s.confidence * 100).toFixed(0)}%</b><span>fingerprint confidence</span></div>
      <div><b>{million(s.samples_used)}</b><span>audio samples used ({dur(s.samples_used / 16000)})</span></div>
      <div><b>{s.epochs_accepted} / {s.epochs_rejected}</b><span>observations accepted / rejected (10 s each)</span></div>
      <div><b>{dur(elapsed)}</b><span>learning so far</span></div>
    </div>
    <p class="quiet small">
      {million(s.samples_seen)} samples heard in all. Only quiet, clean stretches are used, and none are stored.
      {#if sinceLast != null}Fingerprint saved {dur(sinceLast)} ago.{/if}
    </p>

    <div class="chart" role="img" aria-label="Fingerprint confidence over time">
      <svg viewBox="0 0 300 60" preserveAspectRatio="none">
        <line x1="2" y1="4" x2="298" y2="4" class="grid-line" /><line x1="2" y1="31" x2="298" y2="31" class="grid-line" /><line x1="2" y1="58" x2="298" y2="58" class="grid-line" />
        {#if path}<path d={path} fill="none" class="line" />{/if}
      </svg>
      <div class="legend"><span>How it is improving: confidence over time</span><span>{series.length > 1 ? `${dur(series[series.length - 1][0] - series[0][0])} shown` : 'building history…'}</span></div>
    </div>

    <details>
      <summary>Details</summary>
      <h3>Estimated noise reduction by frequency</h3>
      <p class="quiet small">An estimate from the learned fingerprint for camera-like noise. It is not a measured accuracy.</p>
      <div class="bands">
        {#each supp as db, i}
          <div class="band"><div class="bar"><i style="height:{Math.min(100, (db / maxSupp) * 100)}%"></i></div><b>{db.toFixed(0)} dB</b><span>{bands[i]}</span></div>
        {/each}
      </div>
      <dl>
        <dt>Camera tones found</dt>
        <dd>{#if s.tones?.some((t) => t.active)}{s.tones.filter((t) => t.active).map((t) => `${t.hz.toFixed(0)} Hz (+${t.excess_db.toFixed(0)} dB)`).join(', ')}{:else}none confirmed yet{/if}</dd>
        <dt>Repeating modulation</dt>
        <dd>{s.modulation_hz ? `${s.modulation_hz.toFixed(1)} Hz` : 'not seen yet'}</dd>
        <dt>Latency added</dt><dd>{s.latency_ms} ms</dd>
        <dt>CPU: playback / learning</dt><dd>{s.cpu_audio_pct.toFixed(2)}% / {s.cpu_learner_pct.toFixed(2)}% of one core</dd>
        <dt>Overruns / dropped learning samples</dt><dd>{s.overruns} / {s.dropped_samples}</dd>
        <dt>Slow / long-term profile</dt><dd>{dur(s.layers.slow_s)} of evidence / {s.layers.hist_updates ? 'started' : 'not yet'}</dd>
        <dt>Night observations (01:00–04:00)</dt><dd>{s.night_epochs_accepted} accepted</dd>
        {#if s.change_state}<dt>Change in the room sound</dt><dd>{s.change_state === 1 ? 'noticed, checking before learning it' : 'adopted as the new normal'}</dd>{/if}
        <dt>Resets / restores</dt><dd>{s.resets} / {s.restores}</dd>
      </dl>
      {#if s.days?.length}
        <h3>Recent days</h3>
        <table>
          <thead><tr><th>Day</th><th>Accepted</th><th>Rejected</th><th>Night</th><th>Confidence</th></tr></thead>
          <tbody>
            {#each s.days.slice().sort((a, b) => b.day - a.day) as d}
              <tr><td>{new Date(d.day * 86400000).toLocaleDateString()}</td><td>{d.accepted}</td><td>{d.rejected}</td><td>{d.night_accepted}</td><td>{(d.confidence * 100).toFixed(0)}%</td></tr>
            {/each}
          </tbody>
        </table>
      {/if}
      <div class="actions">
        <button class="plain" disabled={busy} onclick={() => command('restore')}>{confirm === 'restore' ? 'Tap again to restore the previous fingerprint' : 'Restore previous fingerprint'}</button>
        <button class="plain danger" disabled={busy} onclick={() => command('reset')}>{confirm === 'reset' ? 'Tap again to relearn from scratch' : 'Reset and relearn'}</button>
      </div>
    </details>
  {/if}
</section>

<style>
  .natural { background: var(--card); border-radius: var(--radius); box-shadow: var(--shadow); padding: 20px 22px; margin: 16px 0; display: grid; gap: 12px; }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  h2 { margin: 0; font-size: 1.15rem; }
  h3 { margin: 14px 0 4px; font-size: .95rem; }
  .chip { font-size: .8rem; padding: 4px 10px; border-radius: 999px; background: var(--bg); color: var(--muted); }
  .chip.warn { color: var(--bad); }
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 12px; }
  .grid div { display: grid; gap: 2px; }
  .grid b { font-size: 1.5rem; letter-spacing: -.01em; }
  .grid span, .small, .quiet { color: var(--muted); font-size: .85rem; margin: 0; }
  .chart svg { width: 100%; height: 70px; display: block; background: var(--bg); border-radius: 10px; }
  .grid-line { stroke: var(--line); stroke-width: .5; vector-effect: non-scaling-stroke; }
  .line { stroke: var(--accent); stroke-width: 2; vector-effect: non-scaling-stroke; }
  .legend { display: flex; justify-content: space-between; color: var(--muted); font-size: .78rem; margin-top: 4px; }
  details { border-top: 1px solid var(--line); padding-top: 10px; }
  summary { cursor: pointer; font-weight: 600; }
  .bands { display: grid; grid-template-columns: repeat(8, 1fr); gap: 6px; align-items: end; text-align: center; margin: 8px 0; }
  .band { display: grid; gap: 2px; justify-items: center; font-size: .78rem; }
  .band .bar { width: 100%; height: 60px; background: var(--bg); border-radius: 8px; display: flex; align-items: flex-end; overflow: hidden; }
  .band .bar i { display: block; width: 100%; background: var(--accent); }
  .band span { color: var(--muted); }
  dl { display: grid; grid-template-columns: max-content 1fr; gap: 6px 16px; margin: 10px 0; font-size: .9rem; }
  dt { color: var(--muted); } dd { margin: 0; }
  table { width: 100%; border-collapse: collapse; font-size: .85rem; }
  th, td { text-align: left; padding: 4px 6px; border-bottom: 1px solid var(--line); }
  .actions { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 10px; }
  .plain { background: none; border: 0; color: var(--accent); padding: 8px; }
  .danger { color: var(--bad); }
  .err { color: var(--bad); margin: 0; }
</style>
