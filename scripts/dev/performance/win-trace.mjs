import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [port = '9338', out, mode = 'profile', phaseTarget] = process.argv.slice(2);
if (!out) throw new Error('usage: node win-trace.mjs <cdp-port> <output-dir>');
mkdirSync(out, { recursive: true });

const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = targets.find((target) =>
	target.type === 'page' &&
	(target.url.startsWith('http://localhost:5183/') || target.url.startsWith('http://tauri.localhost/'))
);
if (!page) throw new Error('main Ryotunes WebView2 target not found');

async function activatePage(waitForUser = false) {
	const response = await fetch(`http://127.0.0.1:${port}/json/activate/${page.id}`);
	if (!response.ok) throw new Error(`Could not activate W71 WebView2 target: ${response.status}`);
	const focusWindow = [
		"$window = Get-Process -Name 'ryotune-omni' -ErrorAction Stop | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1",
		"$shell = New-Object -ComObject WScript.Shell",
		"if (-not $shell.AppActivate($window.Id)) { exit 1 }"
	].join('; ');
	execFileSync('powershell.exe', ['-NoProfile', '-Command', focusWindow], {
		encoding: 'utf8',
		timeout: 5_000,
		windowsHide: true
	});
	const attempts = waitForUser ? 600 : 20;
	for (let attempt = 0; attempt < attempts; attempt += 1) {
		if (await evaluate('document.hasFocus()').catch(() => false)) return true;
		if (waitForUser && attempt === 20) {
			console.log('W71 is paused at the selected phase. Click the Ryotune window background (not the sample button) and leave it in the foreground.');
		}
		await new Promise((resolve) => setTimeout(resolve, 100));
	}
	throw new Error('W71 trace requires the WebView2 window to be focused');
}

const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
	ws.addEventListener('open', resolve, { once: true });
	ws.addEventListener('error', reject, { once: true });
});

let nextId = 0;
let traceCompleteResolve;
const pending = new Map();
ws.addEventListener('message', (event) => {
	const message = JSON.parse(event.data);
	if (message.id && pending.has(message.id)) {
		const callback = pending.get(message.id);
		pending.delete(message.id);
		if (message.error) callback.reject(new Error(message.error.message));
		else callback.resolve(message.result);
	}
	if (message.method === 'Tracing.tracingComplete') traceCompleteResolve?.(message.params);
});

function send(method, params = {}) {
	return new Promise((resolve, reject) => {
		const id = ++nextId;
		pending.set(id, { resolve, reject });
		ws.send(JSON.stringify({ id, method, params }));
	});
}

async function evaluate(expression) {
	const response = await send('Runtime.evaluate', {
		expression,
		awaitPromise: true,
		returnByValue: true
	});
	if (response.exceptionDetails) {
		throw new Error(response.exceptionDetails.exception?.description ?? 'WebView2 evaluation failed');
	}
	return response.result.value;
}

async function withTimeout(promise, timeoutMs) {
	let timeout;
	try {
		return await Promise.race([
			promise,
			new Promise((_, reject) => {
				timeout = setTimeout(() => reject(new Error(`W71 trace exceeded ${timeoutMs} ms`)), timeoutMs);
			})
		]);
	} finally {
		clearTimeout(timeout);
	}
}

async function waitForPageValue(expression, timeoutMs) {
	const deadline = Date.now() + timeoutMs;
	while (Date.now() < deadline) {
		const value = await evaluate(expression).catch(() => null);
		if (value) return value;
		await new Promise((resolve) => setTimeout(resolve, 100));
	}
	throw new Error(`W71 page condition timed out after ${timeoutMs} ms`);
}

async function readTrace(handle) {
	const chunks = [];
	let eof = false;
	while (!eof) {
		const chunk = await send('IO.read', { handle, size: 1_000_000 });
		chunks.push(chunk.base64Encoded ? Buffer.from(chunk.data, 'base64') : Buffer.from(chunk.data));
		eof = chunk.eof;
	}
	await send('IO.close', { handle });
	return Buffer.concat(chunks);
}

function summarizeTrace(trace, profile) {
	const events = trace.traceEvents ?? [];
	const threadNames = events
		.filter((event) => event.ph === 'M' && event.name === 'thread_name')
		.map((event) => ({
			pid: event.pid,
			tid: event.tid,
			name: event.args?.name ?? ''
		}));
	const rendererMains = threadNames.filter((thread) => /RendererMain|CrRendererMain/i.test(thread.name));
	const mainThreads = rendererMains.length
		? rendererMains
		: threadNames.filter((thread) => /Renderer/i.test(thread.name));
	const mainThreadIds = new Set(mainThreads.map((thread) => `${thread.pid}:${thread.tid}`));
	const mainEvents = events.filter((event) =>
		event.ph === 'X' &&
		typeof event.dur === 'number' &&
		mainThreadIds.has(`${event.pid}:${event.tid}`)
	);
	const longEvents = mainEvents
		.filter((event) => event.dur >= 1_000)
		.sort((a, b) => b.dur - a.dur)
		.slice(0, 30)
		.map((event) => ({
			name: event.name,
			category: event.cat,
			startUs: event.ts,
			durationMs: event.dur / 1_000
		}));
	const aggregates = new Map();
	for (const event of mainEvents) {
		const aggregate = aggregates.get(event.name) ?? { name: event.name, count: 0, totalMs: 0, maxMs: 0 };
		const durationMs = event.dur / 1_000;
		aggregate.count += 1;
		aggregate.totalMs += durationMs;
		aggregate.maxMs = Math.max(aggregate.maxMs, durationMs);
		aggregates.set(event.name, aggregate);
	}

	return {
		profile,
		rendererMainThreads: mainThreads,
		mainThreadEventCount: mainEvents.length,
		userTimingMarks: events
			.filter((event) => event.name?.startsWith('W71:'))
			.map((event) => ({ name: event.name, phase: event.ph, startUs: event.ts })),
		longEvents,
		aggregates: [...aggregates.values()]
			.sort((a, b) => b.totalMs - a.totalMs)
			.slice(0, 20)
	};
}

try {
	await send('Page.enable');
	await send('Runtime.enable');
	await evaluate('location.assign("/__perf")').catch(() => {});
	for (let attempt = 0; attempt < 80; attempt += 1) {
		const ready = await evaluate(
			'typeof window.__W71_PREPARE__ === "function" && typeof window.__W71_PROFILE__ === "function"'
		).catch(() => false);
		if (ready) break;
		if (attempt === 79) throw new Error('W71 trace route did not become ready');
		await new Promise((resolve) => setTimeout(resolve, 250));
	}

	const categories = [
		'devtools.timeline',
		'disabled-by-default-devtools.timeline',
		'disabled-by-default-devtools.timeline.frame',
		'blink',
		'blink.user_timing',
		'v8',
		'toplevel',
		'cc',
		'gpu'
	];

	if (mode === 'phase') {
		if (!/^(10000:(control|scroll|list)|50000:(cold-search|search-diagnostic|control|scroll|list))$/.test(phaseTarget ?? '')) {
			throw new Error('usage: win-trace.mjs <cdp-port> <output-dir> phase <10000|50000:cold-search|search-diagnostic|control|scroll|list>');
		}
		const targetSize = Number(phaseTarget.split(':')[0]);
		const runSizes = phaseTarget.endsWith(':cold-search') || phaseTarget.endsWith('search-diagnostic')
			? [targetSize]
			: targetSize === 10_000
				? [1_000, 10_000]
				: [1_000, 10_000, 50_000];
		await evaluate(`window.__W71_TRACE_HOOK__ = ${JSON.stringify({
			target: phaseTarget,
			waiting: '',
			done: ''
		})}`);
		const runResponse = await send('Runtime.evaluate', {
			expression: `window.__W71_RUN__(${JSON.stringify(runSizes)})`,
			awaitPromise: false,
			returnByValue: false
		});
		if (runResponse.exceptionDetails) {
			throw new Error(runResponse.exceptionDetails.exception?.description ?? 'W71 benchmark run failed');
		}
		await waitForPageValue(
			`window.__W71_TRACE_HOOK__?.waiting === ${JSON.stringify(phaseTarget)}`,
			360_000
		);
		const focusBefore = await activatePage(true);
		const complete = new Promise((resolve) => {
			traceCompleteResolve = resolve;
		});
		await send('Tracing.start', {
			transferMode: 'ReturnAsStream',
			streamFormat: 'json',
			traceConfig: {
				recordMode: 'recordUntilFull',
				traceBufferSizeInKb: 16_384,
				includedCategories: categories
			}
		});
		await evaluate('window.__W71_TRACE_HOOK__.release()');
		try {
			await waitForPageValue(
				`window.__W71_TRACE_HOOK__?.done === ${JSON.stringify(phaseTarget)}`,
				180_000
			);
		} finally {
			await send('Tracing.end');
		}
		const completion = await withTimeout(complete, 30_000);
		traceCompleteResolve = undefined;
		if (completion.dataLossOccurred) throw new Error('WebView2 phase trace buffer reported data loss');
		if (!completion.stream) throw new Error('WebView2 did not return a phase trace stream');
		const focusAfter = await evaluate('document.hasFocus()');
		const searchDiagnostic = phaseTarget.endsWith('search-diagnostic')
			? JSON.parse(await evaluate('JSON.stringify(window.__W71_TRACE_HOOK__.searchDiagnostic ?? null)'))
			: undefined;
		const profile = searchDiagnostic ?? JSON.parse(await evaluate(
			`JSON.stringify(window.__W71_TRACE_HOOK__.summary ?? null)`
		));
		if (!profile) throw new Error(`W71 phase ${phaseTarget} did not produce measurement results`);
		const traceBytes = await readTrace(completion.stream);
		const trace = JSON.parse(traceBytes.toString('utf8'));
		const file = `w71-${phaseTarget.replace(':', '-')}.trace.json`;
		writeFileSync(join(out, file), traceBytes);
		const summary = {
			file,
			categories,
			focusBefore,
			focusAfter,
			dataLossOccurred: completion.dataLossOccurred,
			searchDiagnostic,
			...summarizeTrace(trace, profile)
		};
		writeFileSync(join(out, `${file.replace('.trace.json', '-summary.json')}`), `${JSON.stringify(summary, null, 2)}\n`);
		console.log(JSON.stringify({
			file,
			scenario: phaseTarget,
			focusBefore,
			focusAfter,
			samples: phaseTarget.endsWith(':cold-search') || phaseTarget.endsWith('search-diagnostic') ? 1 : 100,
			warmup: phaseTarget.endsWith(':cold-search') || phaseTarget.endsWith('search-diagnostic') ? 0 : 10,
			p50Ms: profile.p50Ms,
			p95Ms: profile.p95Ms,
			maxMs: profile.maxMs,
			searchDiagnostic,
			mainThreadEventCount: summary.mainThreadEventCount,
			longEvents: summary.longEvents.slice(0, 8).map(({ name, durationMs }) => ({ name, durationMs }))
		}));
	} else if (mode === 'benchmark') {
		const benchmarkCategories = [
			'devtools.timeline',
			'disabled-by-default-devtools.timeline',
			'disabled-by-default-devtools.timeline.frame',
			'blink.user_timing',
			'toplevel',
			'cc'
		];
		const runSizes = [1_000, 10_000];
		const focusBefore = await activatePage();
		const complete = new Promise((resolve) => {
			traceCompleteResolve = resolve;
		});
		await send('Tracing.start', {
			transferMode: 'ReturnAsStream',
			streamFormat: 'json',
			traceConfig: {
				recordMode: 'recordContinuously',
				traceBufferSizeInKb: 65_536,
				includedCategories: benchmarkCategories
			}
		});
		try {
			await withTimeout(evaluate(`window.__W71_RUN__(${JSON.stringify(runSizes)})`), 360_000);
		} finally {
			await send('Tracing.end');
		}
		const completion = await withTimeout(complete, 30_000);
		traceCompleteResolve = undefined;
		if (!completion.stream) throw new Error('WebView2 did not return a benchmark trace stream');
		const focusAfter = await evaluate('document.hasFocus()');
		const traceBytes = await readTrace(completion.stream);
		const trace = JSON.parse(traceBytes.toString('utf8'));
		const benchmark = JSON.parse(await evaluate('JSON.stringify(window.__W71_RESULT__ ?? null)'));
		if (!benchmark?.results) throw new Error('W71 benchmark did not return results');
		const file = 'w71-benchmark-10k.trace.json';
		writeFileSync(join(out, file), traceBytes);
		writeFileSync(join(out, 'w71-benchmark-10k-results.json'), `${JSON.stringify(benchmark, null, 2)}\n`);
		const summary = {
			file,
			categories: benchmarkCategories,
			dataLossOccurred: completion.dataLossOccurred,
			focusBefore,
			focusAfter,
			benchmarkResults: benchmark.results.map((result) => ({
				size: result.size,
				control: result.control,
				scroll: result.scroll,
				list: result.list,
				search: result.search
			})),
			...summarizeTrace(trace, { scenario: 'full-benchmark' })
		};
		writeFileSync(join(out, 'w71-trace-summary.json'), `${JSON.stringify({
			protocol: 'W71 full benchmark trace',
			date: new Date().toISOString(),
			userAgent: benchmark.userAgent,
			visibilityState: benchmark.visibilityState,
			hasFocus: benchmark.hasFocus,
			categories: benchmarkCategories,
			summary
		}, null, 2)}\n`);
		console.log(JSON.stringify({
			file,
			focusBefore,
			focusAfter,
			dataLossOccurred: completion.dataLossOccurred,
			traceBytes: traceBytes.length,
			mainThreadEventCount: summary.mainThreadEventCount,
			benchmarkResults: summary.benchmarkResults,
			userTimingMarks: summary.userTimingMarks,
			longEvents: summary.longEvents.slice(0, 10).map(({ name, durationMs }) => ({ name, durationMs }))
		}));
	} else {
	const profiles = [
		{ size: 10_000, scenario: 'cold-search', primeSearch: false, samples: 1, warmup: 0 },
		{ size: 10_000, scenario: 'control', primeSearch: false, samples: 100, warmup: 10 },
		{ size: 10_000, scenario: 'scroll', primeSearch: false, samples: 100, warmup: 10 },
		{ size: 10_000, scenario: 'list', primeSearch: false, samples: 100, warmup: 10 },
		{ size: 50_000, scenario: 'cold-search', primeSearch: false, samples: 1, warmup: 0 },
		{ size: 50_000, scenario: 'warm-search', primeSearch: true, samples: 100, warmup: 10 },
		{ size: 50_000, scenario: 'control', primeSearch: false, samples: 100, warmup: 10 },
		{ size: 50_000, scenario: 'scroll', primeSearch: false, samples: 100, warmup: 10 },
		{ size: 50_000, scenario: 'list', primeSearch: false, samples: 100, warmup: 10 }
	];

	const summaries = [];
	for (const profile of profiles) {
		const focusBefore = await activatePage();
		await evaluate(
			`window.__W71_PREPARE__(${profile.size}, ${profile.primeSearch})`
		);
		const complete = new Promise((resolve) => {
			traceCompleteResolve = resolve;
		});
		await send('Tracing.start', {
			transferMode: 'ReturnAsStream',
			streamFormat: 'json',
			traceConfig: {
				recordMode: 'recordUntilFull',
				traceBufferSizeInKb: 16_384,
				includedCategories: categories
			}
		});

		let result;
		try {
			result = await withTimeout(
				evaluate(`window.__W71_PROFILE__(${JSON.stringify(profile.scenario)}, ${profile.samples}, ${profile.warmup})`),
				180_000
			);
		} finally {
			await send('Tracing.end');
		}

		const completion = await withTimeout(complete, 30_000);
		traceCompleteResolve = undefined;
		if (completion.dataLossOccurred) throw new Error('WebView2 trace buffer reported data loss');
		if (!completion.stream) throw new Error('WebView2 did not return a trace stream');
		const focusAfter = await evaluate('document.hasFocus()');
		const traceBytes = await readTrace(completion.stream);
		const trace = JSON.parse(traceBytes.toString('utf8'));
		const file = `w71-${profile.size}-${profile.scenario}.trace.json`;
		writeFileSync(join(out, file), traceBytes);
		const summary = {
			file,
			categories,
			focusBefore,
			focusAfter,
			...summarizeTrace(trace, result)
		};
		summaries.push(summary);
		console.log(JSON.stringify({
			file,
			scenario: summary.profile.scenario,
			size: summary.profile.size,
			samples: summary.profile.durationsMs.length,
			warmup: summary.profile.warmupCount,
			focusBefore,
			focusAfter,
			mainThreadEventCount: summary.mainThreadEventCount,
			p50Ms: summary.profile.p50Ms,
			p95Ms: summary.profile.p95Ms,
			maxMs: summary.profile.maxMs,
			longEvents: summary.longEvents.slice(0, 5).map(({ name, durationMs }) => ({ name, durationMs }))
		}));
	}

	writeFileSync(join(out, 'w71-trace-summary.json'), `${JSON.stringify({
		protocol: 'W71 trace',
		date: new Date().toISOString(),
		userAgent: await evaluate('navigator.userAgent'),
		visibilityState: await evaluate('document.visibilityState'),
		hasFocus: await evaluate('document.hasFocus()'),
		categories,
		summaries
	}, null, 2)}\n`);
	}
} finally {
	ws.close();
}
