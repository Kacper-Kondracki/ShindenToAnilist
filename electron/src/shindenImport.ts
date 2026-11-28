import { BrowserWindow, session } from 'electron';
import { fileURLToPath } from 'node:url';
import { logEvent } from './diagnostics.js';
import {
  fetchPages,
  listHttpFailure,
  needsVerification,
  ShindenImportFailure,
  ShindenVerificationRequired
} from './shindenListProtocol.js';
export { ShindenImportFailure } from './shindenListProtocol.js';
import { shindenSessionPartition } from './shindenCloudflare.js';

const shindenOrigin = 'https://shinden.pl';
const fetchTimeoutMs = 30_000;
const revealDelayMs = 6_000;
const verificationTimeoutMs = 180_000;
const interactionChannel =
  'shinden-to-anilist:shinden-verification-interaction';
const verificationPreload = fileURLToPath(
  new URL('./shindenVerificationPreload.cjs', import.meta.url)
);

let verificationWindow: BrowserWindow | undefined;

export async function downloadShindenList(
  user: string,
  parent: BrowserWindow,
  icon: string | undefined,
  signal: AbortSignal
): Promise<Buffer> {
  const browserSession = session.fromPartition(shindenSessionPartition);
  const origin = importOrigin();
  const listUrl = new URL(`/user/${user}/animelist`, origin);
  const endpoint = new URL(`/v1/lista/userlist/${user}/anime`, origin);
  let requests = 0;

  async function download() {
    const timeout = AbortSignal.timeout(fetchTimeoutMs);
    const fetchSignal = AbortSignal.any([signal, timeout]);
    try {
      return await fetchPages(async (limit, offset) => {
        endpoint.searchParams.set('limit', String(limit));
        endpoint.searchParams.set('offset', String(offset));
        requests += 1;
        return browserSession.fetch(endpoint.href, {
          headers: { Accept: 'application/json' },
          credentials: 'include',
          cache: 'no-store',
          referrer: listUrl.href,
          redirect: 'error',
          signal: fetchSignal
        });
      });
    } catch (cause) {
      if (signal.aborted) throw cancelled();
      if (timeout.aborted) {
        throw new ShindenImportFailure(
          'deadlineExceeded',
          'Shinden list download timed out'
        );
      }
      if (
        cause instanceof ShindenVerificationRequired ||
        cause instanceof ShindenImportFailure
      ) {
        throw cause;
      }
      throw new ShindenImportFailure(
        'shindenHttp',
        'Shinden list request failed',
        { cause }
      );
    }
  }

  let items: unknown[];
  try {
    items = await download();
  } catch (error) {
    if (!(error instanceof ShindenVerificationRequired)) throw error;
    await verifyListAccess(browserSession, listUrl, user, parent, icon, signal);
    try {
      items = await download();
    } catch (retryError) {
      if (!(retryError instanceof ShindenVerificationRequired))
        throw retryError;
      throw new ShindenImportFailure(
        'verificationFailed',
        'Shinden still requires verification after retrying the list'
      );
    }
    await browserSession.cookies.flushStore().catch(() => {
      logEvent('WARN', 'Could not persist Shinden browser cookies');
    });
  }

  logEvent('INFO', 'Shinden list downloaded in browser session', {
    userId: user,
    entries: items.length,
    requests
  });
  return Buffer.from(
    JSON.stringify({ success: true, message: '', result: { items } })
  );
}

function importOrigin() {
  const fixture = process.env.SHINDEN_DESKTOP_TEST_ORIGIN;
  if (
    fixture !== undefined &&
    process.env.SHINDEN_TO_ANILIST_ELECTRON_DEV === '1'
  ) {
    const url = new URL(fixture);
    if (url.protocol === 'http:' && url.hostname === '127.0.0.1')
      return url.origin;
  }
  return shindenOrigin;
}

function verifyListAccess(
  browserSession: Electron.Session,
  listUrl: URL,
  user: string,
  parent: BrowserWindow,
  icon: string | undefined,
  signal: AbortSignal
): Promise<void> {
  if (signal.aborted || parent.isDestroyed()) throw cancelled();
  if (verificationWindow !== undefined) {
    throw new ShindenImportFailure(
      'verificationAlreadyOpen',
      'Shinden verification window already open'
    );
  }

  const win = new BrowserWindow({
    parent,
    ...(icon === undefined ? {} : { icon }),
    title: 'Shinden – weryfikacja',
    width: 960,
    height: 760,
    minWidth: 720,
    minHeight: 600,
    show: false,
    webPreferences: {
      backgroundThrottling: false,
      contextIsolation: true,
      nodeIntegration: false,
      partition: shindenSessionPartition,
      preload: verificationPreload,
      additionalArguments: [`--shinden-verification-origin=${listUrl.origin}`],
      sandbox: true
    }
  });
  verificationWindow = win;
  logEvent('INFO', 'Shinden verification opened', {
    userList: listUrl.pathname
  });
  const contents = win.webContents;
  contents.setAudioMuted(true);
  contents.setWindowOpenHandler(() => ({ action: 'deny' }));
  contents.on('will-navigate', (event) => {
    if (new URL(event.url).origin !== listUrl.origin) event.preventDefault();
  });
  contents.on('will-redirect', (event) => {
    if (event.isMainFrame && new URL(event.url).origin !== listUrl.origin) {
      event.preventDefault();
    }
  });

  return new Promise((resolve, reject) => {
    const listPaths = [
      `/v1/lista/start/${user}/anime`,
      `/v1/lista/userlist/${user}/anime`
    ];
    const contentsId = contents.id;
    const revealTimer = setTimeout(reveal, revealDelayMs);
    const timeout = setTimeout(
      () => {
        finish(
          new ShindenImportFailure(
            'deadlineExceeded',
            'Shinden verification timed out'
          )
        );
      },
      listUrl.origin === shindenOrigin ? verificationTimeoutMs : 8_000
    );
    let settled = false;

    function reveal() {
      clearTimeout(revealTimer);
      contents.ipc.removeListener(interactionChannel, onInteraction);
      if (!settled && !win.isDestroyed()) {
        win.show();
        logEvent('INFO', 'Shinden verification shown', {
          userList: listUrl.pathname
        });
      }
    }

    function onInteraction(event: Electron.IpcMainEvent) {
      const frame = event.senderFrame;
      if (
        frame !== null &&
        frame.parent === null &&
        URL.parse(frame.url)?.origin === listUrl.origin
      ) {
        reveal();
      }
    }

    function finish(error?: ShindenImportFailure) {
      if (settled) return;
      settled = true;
      clearTimeout(revealTimer);
      clearTimeout(timeout);
      contents.ipc.removeListener(interactionChannel, onInteraction);
      signal.removeEventListener('abort', onCancel);
      browserSession.cookies.removeListener('changed', onCookieChanged);
      browserSession.webRequest.onCompleted(null);
      if (!win.isDestroyed()) win.destroy();
      verificationWindow = undefined;
      logEvent('INFO', 'Shinden verification closed', {
        userList: listUrl.pathname,
        accepted: error === undefined
      });
      if (error === undefined) resolve();
      else reject(error);
    }

    function onCancel() {
      finish(cancelled());
    }

    function onCookieChanged(
      _event: Electron.Event,
      cookie: Electron.Cookie,
      _cause: string,
      removed: boolean
    ) {
      if (
        !removed &&
        cookie.name === 'sh_lp' &&
        cookie.domain?.replace(/^\./, '') === listUrl.hostname &&
        cookie.path === '/'
      ) {
        finish();
      }
    }

    signal.addEventListener('abort', onCancel, { once: true });
    contents.ipc.on(interactionChannel, onInteraction);
    win.once('closed', onCancel);
    contents.on('will-prevent-unload', (event) => event.preventDefault());
    contents.once('render-process-gone', () => {
      finish(
        new ShindenImportFailure(
          'verificationFailed',
          'Shinden verification renderer exited'
        )
      );
    });
    browserSession.cookies.on('changed', onCookieChanged);
    browserSession.webRequest.onCompleted(
      { urls: listPaths.map((path) => `${listUrl.origin}${path}*`) },
      (details) => {
        if (
          details.webContentsId !== contentsId ||
          !listPaths.includes(new URL(details.url).pathname)
        )
          return;
        const headers = new Headers(
          Object.entries(details.responseHeaders ?? {}).map(
            ([name, values]) => [name, values.join(', ')]
          )
        );
        if (needsVerification(details.statusCode, (name) => headers.get(name)))
          return;
        const mime = headers
          .get('content-type')
          ?.split(';')[0]
          ?.trim()
          .toLowerCase();
        if (
          details.statusCode >= 200 &&
          details.statusCode < 300 &&
          mime === 'application/json'
        ) {
          finish();
        } else if (details.statusCode === 403 || details.statusCode === 404) {
          finish(listHttpFailure(details.statusCode));
        }
      }
    );

    void win.loadURL(listUrl.href).catch((cause: unknown) => {
      finish(
        new ShindenImportFailure(
          'verificationFailed',
          'Could not load the Shinden verification page',
          { cause }
        )
      );
    });
  });
}

function cancelled() {
  return new ShindenImportFailure('cancelled', 'Shinden import cancelled');
}
