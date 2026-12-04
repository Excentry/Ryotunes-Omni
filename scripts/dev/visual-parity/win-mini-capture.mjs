import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [port = '9337', out] = process.argv.slice(2);
if (!out) throw new Error('usage: node win-mini-capture.mjs <cdp-port> <output-dir>');
mkdirSync(out, { recursive: true });

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const targets = async () => (await (await fetch(`http://127.0.0.1:${port}/json`)).json());

function connect(target) {
	const ws = new WebSocket(target.webSocketDebuggerUrl);
	const pending = new Map();
	let nextId = 0;
	ws.addEventListener('message', (event) => {
		const msg = JSON.parse(event.data);
		if (!pending.has(msg.id)) return;
		const { resolve, reject } = pending.get(msg.id);
		pending.delete(msg.id);
		if (msg.error) reject(new Error(msg.error.message));
		else resolve(msg.result);
	});
	const ready = new Promise((resolve) => ws.addEventListener('open', resolve, { once: true }));
	const send = async (method, params = {}) => {
		await ready;
		return new Promise((resolve, reject) => {
			const id = ++nextId;
			pending.set(id, { resolve, reject });
			ws.send(JSON.stringify({ id, method, params }));
		});
	};
	const evaluate = async (expression) => {
		const result = await send('Runtime.evaluate', {
			expression,
			awaitPromise: true,
			returnByValue: true
		});
		if (result.exceptionDetails) {
			throw new Error(result.exceptionDetails.exception?.description ?? 'evaluate failed');
		}
		return result.result.value;
	};
	const invoke = (command, args = {}) =>
		evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);
	return { ws, send, evaluate, invoke };
}

async function waitForMini(mainId) {
	for (let attempt = 0; attempt < 40; attempt += 1) {
		const mini = (await targets()).find((target) =>
			target.type === 'page' && target.id !== mainId
		);
		if (mini) return mini;
		await sleep(250);
	}
	throw new Error('mini player WebView did not appear');
}

const mainTarget = (await targets()).find((target) =>
	target.type === 'page' && target.url.startsWith('http://tauri.localhost/')
);
if (!mainTarget) throw new Error('main Ryotunes WebView not found');

const main = connect(mainTarget);
await main.send('Runtime.enable');
await main.send('Page.enable');
await main.invoke('set_volume', { volume: 0 });
const items = await main.invoke('search', { query: 'Daft Punk Get Lucky' });
if (!Array.isArray(items) || !items[0]) throw new Error('search returned no playable track');
await main.invoke('play', { item: items[0] });
await main.invoke('set_volume', { volume: 0 });
await sleep(4000);
await main.invoke('seek', { position: 42 });
await main.invoke('set_volume', { volume: 0 });
await main.invoke('open_mini');

const miniTarget = await waitForMini(mainTarget.id);
const mini = connect(miniTarget);
await mini.send('Runtime.enable');
await mini.send('Page.enable');
await mini.send('Emulation.setDeviceMetricsOverride', {
	width: 724,
	height: 356,
	deviceScaleFactor: 1,
	mobile: false
});

async function capture(name) {
	await sleep(1200);
	const { data } = await mini.send('Page.captureScreenshot', { format: 'png' });
	writeFileSync(join(out, `${name}.png`), Buffer.from(data, 'base64'));
	console.log(name);
}

await capture('mini-now');
for (const [name, index] of [['mini-lyrics', 2], ['mini-queue', 3]]) {
	const clicked = await mini.evaluate(
		`(() => { const button = document.querySelector('.ryo-mini-v2-tabs button:nth-child(${index})'); if (!button) return false; button.click(); return true; })()`
	);
	if (!clicked) throw new Error(`${name} tab control not found`);
	await capture(name);
}
const playback = await main.invoke('get_playback');
writeFileSync(join(out, 'playback.json'), JSON.stringify(playback, null, 2));
await mini.invoke('close_mini');
mini.ws.close();
main.ws.close();
