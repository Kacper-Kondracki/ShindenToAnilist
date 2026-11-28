// Local integration test. Run with a graphical session and an isolated profile.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { copyFile, mkdtemp, readFile, rm } from 'node:fs/promises';
import { createServer as createHttpServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createServer } from 'vite';

const [desktop, executable, ...extraArgs] = process.argv.slice(2);
assert.ok(desktop === 'tauri' || desktop === 'electron');
assert.ok(executable, 'Pass the desktop executable as the second argument');
const temporary = await mkdtemp(join(tmpdir(), 'sta-desktop-test-'));
const fixture = new URL('./fixtures/', import.meta.url);
const database = join(temporary, 'database.jsonl');
await copyFile(new URL('desktop-db.jsonl', fixture), database);
const page = JSON.parse(
  await readFile(new URL('desktop-shinden.json', fixture))
);
const calls = new Map();
let finish;
let restarted = false;
let requestsBeforeInvalidation;
let sessionCookie = 'fixture-114';

const driver = `
import * as tauri from '/src/lib/api/tauriService.ts';
import * as electron from '/src/lib/api/protobufService.ts';
import { callTauri, callRpc } from '/src/lib/api/runtime.ts';
import { ErrorKind } from '/src/lib/gen/shinden_to_anilist/v1/error_pb.ts';

const backend = ${desktop === 'tauri'} ? tauri : electron;
const check = (ok, detail) => { if (!ok) throw new Error(detail); };
const report = (data) => fetch('/result', { method: 'POST', body: JSON.stringify(data) });
const fetchList = (id, signal) => backend.fetchSourceList(1, String(id), undefined, { signal });
const expectError = async (promise, kind) => {
  try { await promise; } catch (error) {
    check(error.kind === kind, JSON.stringify({expected: kind, actual: error.kind, message: error.message}));
    return;
  }
  throw new Error('Expected error ' + kind);
};

async function testDesktop() {
  const { databaseVersion } = await backend.loadDatabase(${JSON.stringify(database)});
  for (const [index, id] of [101, 102, 102, 103, 104, 113].entries()) {
    const { sourceVersion } = await fetchList(id);
    check(sourceVersion === BigInt(index + 1), 'source version');
    await report({ id, ok: true });
  }
  const controller = new AbortController();
  const cancelled = expectError(fetchList(105, controller.signal), ErrorKind.CANCELLED);
  await fetch('/wait-for-verification');
  controller.abort();
  await cancelled;
  await report({ id: 105, ok: true });
  for (const [id, kind] of [
    [106, ErrorKind.DEADLINE_EXCEEDED], [107, ErrorKind.SHINDEN_JSON],
    [109, ErrorKind.SHINDEN_HTTP], [110, ErrorKind.SOURCE_LIST_PRIVATE],
    [111, ErrorKind.SOURCE_LIST_NOT_FOUND], [112, ErrorKind.VERIFICATION_WINDOW_FAILED]
  ]) {
    await expectError(fetchList(id), kind);
    await report({ id, ok: true });
  }
  const { sourceVersion } = await fetchList(108);
  check(sourceVersion === 7n, 'failed or cancelled import changed the source');
  const match = await backend.matchSourceList();
  check(match.sourceVersion === sourceVersion && match.databaseVersion === databaseVersion, 'match snapshot');
  const { entries } = await backend.getSourceFull();
  check(entries.length === 2, 'pagination');
  await report({ id: 108, ok: true });
  const fields = {
    path: ${JSON.stringify(join(temporary, 'list.xml'))},
    matches: [{ sourceId: 101n, databaseId: 1n, watchStatus: 2 }],
    expectedSourceVersion: sourceVersion, expectedDatabaseVersion: databaseVersion
  };
  const save = (request) => ${desktop === 'tauri'}
    ? callTauri('export_xml', JSON.parse(JSON.stringify(request, (_, value) => typeof value === 'bigint' ? String(value) : value)))
    : callRpc((client) => client.exportWorkspaceXml(request));
  await save(fields);
  await backend.loadDatabase(${JSON.stringify(database)});
  await expectError(save(fields), ErrorKind.DATABASE_CHANGED);
  await fetchList(114);
}

async function testSessionReuse() {
  await fetchList(114);
  await fetch('/invalidate-session', { method: 'POST' });
  await fetchList(114);
}

try {
  const phase = await (await fetch('/session-phase')).text();
  await (phase === 'restart' ? testSessionReuse() : testDesktop());
  await report({ done: true });
} catch (error) {
  await report({ done: true, error: String(error), kind: error.kind });
}
`;

function reply(res, status, body, headers = {}) {
  res.writeHead(status, { 'cache-control': 'no-store', ...headers });
  res.end(body);
}
function json(res, body) {
  reply(res, 200, JSON.stringify(body), { 'content-type': 'application/json' });
}
const turnstile = { 'x-sh-turnstile': '1' };
const cloudflare = { 'cf-mitigated': 'challenge' };
const html = (script, widget = '') =>
  `<!doctype html>${widget}<script>${script}</script>`;
const start = (id) => `/v1/lista/start/${id}/anime`;
const origin = 'http://127.0.0.1:4173';
let outsidePageLoaded = false;
const frameServer = createHttpServer((req, res) => {
  const contentType = { 'content-type': 'text/html' };
  if (req.url === '/frame') {
    return reply(
      res,
      200,
      html(
        `const inner = document.createElement('iframe');
         window.addEventListener('message', (event) => {
           if (event.origin === '${frameOrigin}' && event.source === inner.contentWindow &&
               event.data === 'verification frame ready') {
             parent.postMessage(event.data, '${origin}');
           }
         });
         inner.srcdoc = "<script>parent.postMessage('verification frame ready', '${frameOrigin}')<" + "/script>";
         document.documentElement.append(inner);`
      ),
      contentType
    );
  }
  if (req.url === '/outside') {
    return reply(res, 200, html("fetch('/outside-loaded')"), contentType);
  }
  if (req.url === '/outside-loaded') outsidePageLoaded = true;
  reply(res, 204, '');
});
await new Promise((resolve) => frameServer.listen(0, '127.0.0.1', resolve));
const frameOrigin = `http://127.0.0.1:${frameServer.address().port}`;
let revealCancellation;
const cancellation = new Promise((resolve) => {
  revealCancellation = resolve;
});
const server = await createServer({
  configFile: false,
  root: fileURLToPath(new URL('..', import.meta.url)),
  server: { host: '127.0.0.1', port: 4173, strictPort: true, hmr: false },
  plugins: [
    {
      name: 'desktop-fixture',
      configureServer(vite) {
        vite.middlewares.use(async (req, res, next) => {
          const url = new URL(req.url, 'http://127.0.0.1:4173');
          if (url.pathname === '/') {
            return reply(
              res,
              200,
              '<!doctype html><script type="module" src="/desktop-driver.js"></script>',
              { 'content-type': 'text/html' }
            );
          }
          if (url.pathname === '/desktop-driver.js') {
            return reply(res, 200, driver, {
              'content-type': 'text/javascript'
            });
          }
          if (url.pathname === '/result') {
            let body = '';
            for await (const chunk of req) body += chunk;
            const result = JSON.parse(body);
            console.log(desktop, result);
            reply(res, 204, '');
            if (result.done) finish(result);
            return;
          }
          if (url.pathname === '/wait-for-verification') {
            await cancellation;
            return reply(res, 204, '');
          }
          if (url.pathname === '/session-phase') {
            return reply(res, 200, restarted ? 'restart' : 'initial');
          }
          if (url.pathname === '/invalidate-session' && req.method === 'POST') {
            requestsBeforeInvalidation = calls.get(114)?.length;
            sessionCookie = 'fixture-114-renewed';
            return reply(res, 204, '');
          }
          const match = url.pathname.match(
            /^\/(?:user\/(\d+)\/animelist|v1\/lista\/(userlist|start)\/(\d+)\/anime|verify\/(\d+))$/
          );
          if (!match) return next();
          const [, profile, action, api, verify] = match;
          const id = Number(profile || api || verify);
          if (profile) {
            if (id === 105) revealCancellation();
            const script =
              {
                102: "fetch('/verify/102')",
                103: `fetch('${start(id)}').then(() => {
              const widget = document.querySelector('.lista-turnstile > div');
              const frame = document.createElement('iframe');
              window.addEventListener('message', (event) => {
                if (event.origin !== '${frameOrigin}' || event.source !== frame.contentWindow ||
                    event.data !== 'verification frame ready') return;
                widget.style.display = 'block';
                setTimeout(() => fetch('/verify/103'), 1200);
              });
              frame.src = '${frameOrigin}/frame';
              widget.append(frame);
            })`,
                104: `setTimeout(() => fetch('${start(id)}'), 6700)`,
                106: `location.replace('${frameOrigin}/outside')`,
                112: "fetch('/verify/112')",
                113: `fetch('${start(id)}')`,
                114: "fetch('/verify/114')"
              }[id] ?? '';
            const widget =
              id === 103
                ? '<div class="lista-turnstile"><div style="display:none;height:48px"></div></div>'
                : '';
            return reply(res, 200, html(script, widget), {
              'content-type': 'text/html'
            });
          }
          if (verify) {
            const value = id === 114 ? sessionCookie : `fixture-${id}`;
            return reply(res, 204, '', {
              'set-cookie': `sh_lp=${value}; Max-Age=1800; Path=/; HttpOnly`
            });
          }
          if (action === 'start') {
            if (id === 103) return reply(res, 403, '', turnstile);
            return json(res, page);
          }
          const requests = calls.get(id) ?? [];
          calls.set(id, requests);
          requests.push([
            url.searchParams.get('limit'),
            url.searchParams.get('offset')
          ]);
          if (id === 107)
            return reply(res, 200, '{', { 'content-type': 'application/json' });
          if (id === 109) return req.socket.destroy();
          if (id === 110 || id === 111)
            return reply(res, id === 110 ? 403 : 404, '');
          if ([105, 106, 112].includes(id))
            return reply(res, 403, '', turnstile);
          if (
            id === 114 &&
            !req.headers.cookie?.split('; ').includes(`sh_lp=${sessionCookie}`)
          ) {
            return reply(res, 403, '', turnstile);
          }
          if (id === 102 || id === 103) {
            if (!req.headers.cookie?.includes(`sh_lp=fixture-${id}`)) {
              return reply(res, 403, '', id === 103 ? cloudflare : turnstile);
            }
          }
          if ([104, 113].includes(id) && requests.length === 1)
            return reply(res, 403, '', turnstile);
          if (id === 108) {
            if (requests.at(-1)[0] === '99999') return reply(res, 422, '');
            return json(res, {
              count: 2,
              items: [
                { ...page.items[0], titleId: 101 + Number(requests.at(-1)[1]) }
              ]
            });
          }
          return json(res, page);
        });
      }
    }
  ]
});
await server.listen();
const localState = join(temporary, 'state');
const appOptions = {
  env: {
    ...process.env,
    XDG_STATE_HOME: localState,
    XDG_CONFIG_HOME: join(temporary, 'config'),
    XDG_DATA_HOME: join(temporary, 'data'),
    XDG_CACHE_HOME: join(temporary, 'cache'),
    LOCALAPPDATA: localState,
    APPDATA: join(temporary, 'data'),
    SHINDEN_DESKTOP_TEST_ORIGIN: origin,
    SHINDEN_DESKTOP_TEST_FRAME_ORIGIN: frameOrigin,
    SHINDEN_TO_ANILIST_RENDERER_URL: origin + '/',
    SHINDEN_TO_ANILIST_ELECTRON_DEV: '1',
    SHINDEN_TO_ANILIST_RESOURCE_DIR: resolve(
      fileURLToPath(new URL('../../electron/build', import.meta.url))
    )
  },
  stdio: 'inherit'
};
async function runDesktop() {
  const done = new Promise((resolve) => {
    finish = resolve;
  });
  const app = spawn(resolve(executable), extraArgs, appOptions);
  const exited = once(app, 'exit');
  let timer;
  try {
    const result = await Promise.race([
      done,
      exited.then(([code]) => {
        throw new Error(`Desktop exited ${code}`);
      }),
      new Promise((_, reject) => {
        timer = setTimeout(
          () => reject(new Error('Desktop fixture timed out')),
          50000
        );
      })
    ]);
    assert.equal(result.error, undefined);
  } finally {
    clearTimeout(timer);
    app.kill();
    await exited;
  }
}
try {
  await runDesktop();
  restarted = true;
  await runDesktop();
  assert.equal(
    requestsBeforeInvalidation,
    3,
    'saved session should work on the first request after restart'
  );
  assert.equal(
    calls.get(114)?.length,
    5,
    'a rejected session should be verified and retried once'
  );
  assert.equal(
    outsidePageLoaded,
    false,
    'external page loaded in the main frame'
  );
  assert.deepEqual(calls.get(101), [['99999', '0']]);
  assert.deepEqual(calls.get(102), [
    ['99999', '0'],
    ['99999', '0'],
    ['99999', '0']
  ]);
  assert.deepEqual(calls.get(108), [
    ['99999', '0'],
    ['100', '0'],
    ['1', '1']
  ]);
  assert.match(
    await readFile(join(temporary, 'list.xml'), 'utf8'),
    /<series_animedb_id>1<\/series_animedb_id>/
  );
  const log = await readFile(
    join(localState, 'ShindenToAnilist', 'logs', desktop + '.log'),
    'utf8'
  );
  const events = (id) =>
    log.split('\n').filter((line) => line.includes(`/user/${id}/animelist`));
  for (const id of [101, 110, 111]) assert.equal(events(id).length, 0);
  for (const id of [102, 113, 114])
    assert.deepEqual(
      events(id).map(
        (line) => /verification (opened|closed|shown)/.exec(line)?.[1]
      ),
      id === 114
        ? ['opened', 'closed', 'opened', 'closed']
        : ['opened', 'closed']
    );
  for (const id of [103, 104, 106]) {
    const [opened, shown, closed] = events(id);
    assert.match(shown, /verification shown/);
    assert.match(closed, /verification closed/);
    const time = (line) => Date.parse(/\d{4}-\d\d-\d\dT[\d:.]+Z/.exec(line)[0]);
    const elapsed = time(shown) - time(opened);
    if (id === 103)
      assert.ok(elapsed < 6000, `Widget was shown after ${elapsed} ms`);
    else
      assert.ok(
        elapsed >= 5900 && elapsed < 6750,
        `Reveal timer fired after ${elapsed} ms`
      );
  }
  console.log(`${desktop}: browser session and workspace contracts verified`);
} finally {
  await server.close();
  await new Promise((resolve) => frameServer.close(resolve));
  await rm(temporary, { recursive: true, force: true, maxRetries: 3 });
}
