# Windows WebView2 performance harness

Run the W71 workload from the repository root in PowerShell:

```powershell
./scripts/dev/performance/run-windows.ps1 -LibmpvDir (Resolve-Path '.libmpv/6a6ac973-x64-gpl').Path
```

Capture focused Chromium traces for cold/warm search, controls, scroll and list updates at 10k/50k:

```powershell
./scripts/dev/performance/run-windows.ps1 -LibmpvDir (Resolve-Path '.libmpv/6a6ac973-x64-gpl').Path -Trace
```

Trace the complete 1k-to-10k benchmark flow when isolated profiles do not reproduce a reported delay:

```powershell
./scripts/dev/performance/run-windows.ps1 -LibmpvDir (Resolve-Path '.libmpv/6a6ac973-x64-gpl').Path -TraceBenchmark
```

Capture only one phase within the real sequential benchmark. Preceding phases run untraced; the app is activated immediately before capture:

```powershell
./scripts/dev/performance/run-windows.ps1 -LibmpvDir (Resolve-Path '.libmpv/6a6ac973-x64-gpl').Path -TracePhase 10000:control
```

Supported phases are `10000:control`, `10000:scroll`, `10000:list`, `50000:cold-search`, `50000:search-diagnostic`, `50000:control`, `50000:scroll`, and `50000:list`. `50000:search-diagnostic` builds the index once, then measures the first fuzzy ranking, substring ranking, prefix ranking, repeated fuzzy ranking, and repeated index construction in that order on a fresh WebView page. Synthetic rows use `$state.raw`, matching the large library list's non-proxied state.

Trace runs activate the app and wait for focus. Profile mode records focus before and after each scenario; phase mode waits for the selected phase in the real sequential benchmark, records focus before and after, and aborts on trace-buffer loss. Benchmark mode runs 1k and then 10k, records focus around the run, and includes phase marks for control, scroll, and list; its rolling buffer can report overwritten events. Trace files include renderer event timings; summaries report renderer main-thread events of at least 1 ms and category totals. These are diagnostic traces, not benchmark samples.

The script starts a Tauri development build with an isolated application identifier and a WebView2 debugging port bound to loopback. It refuses to use the run if either the debugging port or Vite's configured port (`5183`) is occupied. It does not remove application profiles. The app and its child processes are stopped when the run ends.

The development-only `ui/src/routes/__perf/+page.svelte` route measures the production `localsearch` and `rowWindow` helpers and renders the production `TrackRow` component with deterministic synthetic songs. It runs 10 warm-ups and 100 samples for 1,000, 10,000, and 50,000 items. Search cases cover a broad title prefix, artist metadata, and a one-character typo. It records one cold first-search sample and initial index construction separately, then measures warm search, local control dispatch, control-to-next-paint, scrolling, virtualized list updates, and artwork decode.

Artwork samples replace 24 visible `TrackRow` images with unique 96×96 inline SVG data URLs, decode them in parallel, and never call a network image service. The scroll container disables pointer interaction and its rows omit menus, ratings, and playback callbacks so synthetic items cannot trigger playback, rating, menus, or hover stream warming.

The output directory defaults to `%TEMP%\\ryotunes-w71-<UTC timestamp>`. It contains:

- `w71-webview2.json`: raw measurements, WebView2 user agent, focus/visibility state and viewport.
- `w71-environment.json`: Windows build, CPU, RAM, display size, Node/pnpm versions, Git commit and dirty paths.
- `tauri-dev.stdout.log` and `tauri-dev.stderr.log`: app and Vite startup logs.

Timings include Svelte update and one `requestAnimationFrame` where noted; they are not a calibrated input-to-photon measurement. Artwork excludes network transfer, HTTP caching, and production `ArtworkImage` behavior. The harness measures the desktop WebView2 and real row component, but does not substitute a 50,000-item authenticated library or a real media provider. Review focus state, viewport, logs, and these limits before comparing runs.
