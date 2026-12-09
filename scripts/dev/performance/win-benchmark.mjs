import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [port = '9338', out] = process.argv.slice(2);
if (!out) throw new Error('usage: node win-benchmark.mjs <cdp-port> <output-dir>');
mkdirSync(out, { recursive: true });

const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = targets.find((target) =>
	target.type === 'page' &&
	(target.url.startsWith('http://localhost:5183/') || target.url.startsWith('http://tauri.localhost/'))
);
if (!page) throw new Error('main Ryotunes WebView2 target not found');

const activation = await fetch(`http://127.0.0.1:${port}/json/activate/${page.id}`);
if (!activation.ok) throw new Error(`Could not activate W71 WebView2 target: ${activation.status}`);

const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
	ws.addEventListener('open', resolve, { once: true });
	ws.addEventListener('error', reject, { once: true });
});

let nextId = 0;
const pending = new Map();
ws.addEventListener('message', (event) => {
	const message = JSON.parse(event.data);
	const callback = pending.get(message.id);
	if (!callback) return;
	pending.delete(message.id);
	if (message.error) callback.reject(new Error(message.error.message));
	else callback.resolve(message.result);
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
				timeout = setTimeout(() => reject(new Error(`W71 run exceeded ${timeoutMs} ms`)), timeoutMs);
			})
		]);
	} finally {
		clearTimeout(timeout);
	}
}

try {
	await send('Page.enable');
	await send('Runtime.enable');
	await evaluate('location.assign("/__perf")').catch(() => {});

	for (let attempt = 0; attempt < 80; attempt += 1) {
		const ready = await evaluate('typeof window.__W71_RUN__ === "function"').catch(() => false);
		if (ready) break;
		if (attempt === 79) throw new Error('W71 route did not become ready');
		await new Promise((resolve) => setTimeout(resolve, 250));
	}

	const focusAtStart = await evaluate('document.hasFocus()');
	if (!focusAtStart) {
		throw new Error('W71 benchmark requires the WebView2 window to be focused');
	}

	await withTimeout(evaluate('window.__W71_RUN__()'), 240_000);
	const encodedResult = await evaluate('JSON.stringify(window.__W71_RESULT__ ?? null)');
	const result = encodedResult ? JSON.parse(encodedResult) : null;
	if (!result?.results || result.results.length !== 3) {
		const state = await evaluate('JSON.stringify({status: document.querySelector("main > p")?.textContent, title: document.title})');
		throw new Error(`W71 benchmark returned incomplete results: ${state}`);
	}
	result.focusAtStart = focusAtStart;

	writeFileSync(join(out, 'w71-webview2.json'), `${JSON.stringify(result, null, 2)}\n`);
	console.log(JSON.stringify(result, null, 2));
} finally {
	ws.close();
}
