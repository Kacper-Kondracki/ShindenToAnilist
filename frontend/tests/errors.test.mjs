import assert from 'node:assert/strict';
import { test } from 'node:test';
import { create, fromBinary, toBinary } from '@bufbuild/protobuf';
import {
  Code,
  ConnectError,
  createClient,
  encodeBinaryHeader
} from '@connectrpc/connect';
import { setTrailerStatus } from '@connectrpc/connect/protocol-grpc';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { createServer } from 'vite';

function grpcWebTrailers(error) {
  const headers =
    error instanceof Headers ? error : setTrailerStatus(new Headers(), error);
  const trailer = Buffer.from(
    Array.from(headers, ([key, value]) => `${key}: ${value}\r\n`).join('')
  );
  const frame = Buffer.alloc(5);
  frame[0] = 0x80;
  frame.writeUInt32BE(trailer.length, 1);
  return new Response(Buffer.concat([frame, trailer]), {
    headers: { 'content-type': 'application/grpc-web+proto' }
  });
}

test('desktop transports preserve failure kinds and developer diagnostics', async (t) => {
  const vite = await createServer({
    configFile: false,
    plugins: [svelte({ prebundleSvelteLibraries: false })],
    optimizeDeps: { noDiscovery: true },
    environments: { ssr: { optimizeDeps: { noDiscovery: true } } },
    server: { middlewareMode: true, ws: false, watch: null }
  });
  t.after(() => vite.close());

  const runtime = await vite.ssrLoadModule('/src/lib/api/runtime.ts');
  const { AppFailure, ErrorKind, userErrorMessage } = await vite.ssrLoadModule(
    '/src/lib/api/errors.ts'
  );
  const { AppErrorSchema, LegacyAppErrorSchema } = await vite.ssrLoadModule(
    '/src/lib/gen/shinden_to_anilist/v1/error_pb.ts'
  );
  const grpc = await vite.ssrLoadModule('/src/lib/api/protobufService.ts');

  const failure = { kind: ErrorKind.DATABASE_MISSING_RELEASE_ASSET };
  const grpcError = new ConnectError(
    'ERROR_KIND_DATABASE_MISSING_RELEASE_ASSET',
    Code.FailedPrecondition,
    undefined,
    [{ desc: AppErrorSchema, value: failure }]
  );

  await t.test(
    'Tauri and gRPC-Web produce the same database message',
    async (t) => {
      t.mock.method(globalThis, 'fetch', async () =>
        grpcWebTrailers(grpcError)
      );
      globalThis.window = {
        __TAURI_INTERNALS__: {
          invoke: async () => {
            throw failure;
          }
        }
      };
      t.after(() => delete globalThis.window);

      const rejected = async (promise) => {
        const [result] = await Promise.allSettled([promise]);
        assert.equal(result.status, 'rejected');
        assert.ok(result.reason instanceof AppFailure);
        assert.equal(result.reason.kind, failure.kind);
        return result.reason;
      };

      const rpcFailure = await rejected(grpc.downloadDatabase('/tmp/example'));
      const tauriFailure = await rejected(
        runtime.callTauri('download_database')
      );
      assert.equal(rpcFailure.cause.code, Code.FailedPrecondition);
      assert.equal(tauriFailure.cause, failure);
      assert.equal(
        userErrorMessage(rpcFailure, ''),
        userErrorMessage(tauriFailure, '')
      );
      assert.match(userErrorMessage(rpcFailure, ''), /pliku bazy anime/);
    }
  );

  await t.test('Electron preserves native service failures', async () => {
    const { createElectronTransport } = await vite.ssrLoadModule(
      '/src/lib/api/electronTransport.ts'
    );
    const { ShindenToAnilistService } = await vite.ssrLoadModule(
      '/src/lib/gen/shinden_to_anilist/v1/service_pb.ts'
    );
    const transport = createElectronTransport({
      call: async (method) => {
        assert.equal(method, 'DownloadDatabase');
        return {
          ok: true,
          value: {
            isError: true,
            data: toBinary(
              AppErrorSchema,
              create(AppErrorSchema, {
                kind: ErrorKind.DATABASE_HTTP,
                httpStatus: 429
              })
            )
          }
        };
      }
    });
    const client = createClient(ShindenToAnilistService, transport);
    await assert.rejects(
      client.downloadDatabase({ path: '/tmp/example' }),
      (error) => {
        assert.ok(error instanceof AppFailure);
        assert.equal(error.kind, ErrorKind.DATABASE_HTTP);
        assert.equal(error.httpStatus, 429);
        assert.equal(error.reported, true);
        return true;
      }
    );
  });

  await t.test(
    'older gRPC errors keep their kind and HTTP status',
    async (t) => {
      t.mock.method(globalThis, 'fetch', async () =>
        grpcWebTrailers(
          new Headers({
            'grpc-status': '13',
            'grpc-message': 'Arbitrary%20server%20wording',
            'grpc-status-details-bin': encodeBinaryHeader(
              create(LegacyAppErrorSchema, {
                kind: ErrorKind.SHINDEN_HTTP,
                http: { status: 403 }
              }),
              LegacyAppErrorSchema
            )
          })
        )
      );
      await assert.rejects(grpc.fetchSourceList(1, '123'), (error) => {
        assert.equal(error.kind, ErrorKind.SHINDEN_HTTP);
        assert.equal(error.httpStatus, 403);
        return true;
      });
    }
  );

  await t.test(
    'guarded export requires support from the standalone server',
    async (t) => {
      t.mock.method(globalThis, 'fetch', async (url) => {
        assert.match(String(url), /\/ExportWorkspaceXml$/);
        return grpcWebTrailers(
          new ConnectError('Unsupported', Code.Unimplemented)
        );
      });
      await assert.rejects(
        grpc.exportXml([], '/tmp/export.xml', {
          sourceVersion: 1n,
          databaseVersion: 2n
        }),
        { kind: ErrorKind.SERVICE_UPGRADE_REQUIRED }
      );
    }
  );

  await t.test(
    'aborting Electron Shinden import closes the browser-backed stream',
    async () => {
      const { createElectronTransport } = await vite.ssrLoadModule(
        '/src/lib/api/electronTransport.ts'
      );
      const { ShindenToAnilistService } = await vite.ssrLoadModule(
        '/src/lib/gen/shinden_to_anilist/v1/service_pb.ts'
      );
      const { SourceProvider } = await vite.ssrLoadModule(
        '/src/lib/gen/shinden_to_anilist/v1/common_pb.ts'
      );
      const reading = Promise.withResolvers();
      const pending = Promise.withResolvers();
      const closed = [];
      const transport = createElectronTransport({
        openShindenList: async (user) => {
          assert.equal(user, '196402');
          return { ok: true, value: 42 };
        },
        readStream: (id) => {
          assert.equal(id, 42);
          reading.resolve();
          return pending.promise;
        },
        closeStream: async (id) => {
          closed.push(id);
          pending.resolve({ ok: true, value: null });
        }
      });
      const abort = new AbortController();
      const client = createClient(ShindenToAnilistService, transport);
      const stream = client.fetchSourceList(
        { provider: SourceProvider.SHINDEN, user: '196402' },
        { signal: abort.signal }
      );
      const next = stream[Symbol.asyncIterator]().next();
      await reading.promise;
      abort.abort();
      await assert.rejects(next, (error) => {
        assert.ok(error instanceof AppFailure);
        assert.equal(error.kind, ErrorKind.CANCELLED);
        return true;
      });
      assert.deepEqual(closed, [42]);
    }
  );

  await t.test(
    'Electron directory failures use the same public contract',
    async (t) => {
      globalThis.shindenToAnilist = {
        getAppPaths: async () => ({ ok: false, error: 'appPathsFailed' })
      };
      t.after(() => delete globalThis.shindenToAnilist);

      await assert.rejects(runtime.resolveAppPaths(), (error) => {
        assert.ok(error instanceof AppFailure);
        assert.equal(error.kind, ErrorKind.APP_PATHS_FAILED);
        return true;
      });
    }
  );

  await t.test(
    'renderer diagnostics forward new failures and redact credentials',
    async (t) => {
      const { reportFailure } = await vite.ssrLoadModule(
        '/src/lib/api/diagnostics.ts'
      );
      const entries = [];
      globalThis.shindenToAnilist = {
        reportFailure: (operation, detail) =>
          entries.push({ operation, detail })
      };
      t.after(() => delete globalThis.shindenToAnilist);

      reportFailure(
        'load_database',
        new AppFailure(ErrorKind.DATABASE_IO, undefined, undefined, true)
      );
      reportFailure('source_import', new AppFailure(ErrorKind.CANCELLED));
      reportFailure(
        'source_import',
        new Error('https://example.test/list?secret=token', {
          cause: new Error('cf_clearance=sensitive-value')
        })
      );

      assert.equal(entries.length, 1);
      assert.equal(entries[0].operation, 'source_import');
      assert.match(entries[0].detail, /Caused by:/);
      assert.match(entries[0].detail, /cf_clearance=\[redacted\]/);
      assert.doesNotMatch(entries[0].detail, /secret=token|sensitive-value/);
    }
  );

  await t.test(
    'local exceptions stay intact and use a safe fallback',
    async () => {
      const error = new TypeError('EACCES: /tmp/example', {
        cause: new Error('permission denied')
      });
      await assert.rejects(
        runtime.callRpc(async () => {
          throw error;
        }),
        (caught) => caught === error
      );
      assert.equal(
        userErrorMessage(error, 'Operacja nie powiodła się.'),
        'Operacja nie powiodła się.'
      );
    }
  );

  await t.test(
    'an incomplete stream cannot report a successful import',
    async (t) => {
      t.mock.method(globalThis, 'fetch', async () => grpcWebTrailers());
      await assert.rejects(
        grpc.fetchSourceList(1, '123'),
        /ended without a valid completion event/
      );
    }
  );

  await t.test(
    'failed import after verification keeps its own recovery path',
    async () => {
      const { createShindenCloudflareController } = await vite.ssrLoadModule(
        '/src/lib/features/shinden/cloudflareController.svelte.ts'
      );
      const clearance = { cfClearance: 'test' };
      let saved = false;
      let outcome = 'failed';
      let closeVerification = false;
      const controller = createShindenCloudflareController({
        openVerification: async () => {
          if (closeVerification) throw new AppFailure(ErrorKind.CANCELLED);
          return clearance;
        },
        applyClearance: async () => ({ accepted: true }),
        retry: async () => outcome,
        saveClearance: () => {
          saved = true;
        }
      });
      const request = {
        provider: 'shinden',
        query: '123',
        sourceUser: {},
        message: 'Weryfikacja Shindena'
      };

      controller.block(request);
      await controller.resolve();
      assert.equal(controller.state.status, 'idle');
      assert.equal(saved, true);

      outcome = 'challenge';
      saved = false;
      controller.block(request);
      await controller.resolve();
      assert.equal(controller.state.status, 'failed');
      assert.match(controller.state.message, /nadal wymaga weryfikacji/);
      assert.equal(saved, false);

      closeVerification = true;
      await controller.resolve();
      assert.equal(controller.state.status, 'blocked');
      assert.match(controller.state.message, /weryfikacja została przerwana/i);
      assert.equal(saved, false);
    }
  );
  await t.test(
    'database update failures keep a usable local database',
    async (t) => {
      let failedUpdateCommand = 'check_database_update';
      let hasLocalDatabase = true;
      let localDatabaseCorrupt = false;
      let remoteUpToDate = false;
      let downloads = 0;
      const databasePath = '/tmp/test-database.jsonl';
      const tauri = {
        invoke: async (command, args) => {
          if (command === failedUpdateCommand) {
            throw { kind: ErrorKind.DATABASE_HTTP, httpStatus: 404 };
          }
          switch (command) {
            case 'app_paths':
              return { database: databasePath };
            case 'check_database_update':
              return {
                status: {
                  needsUpdate: !remoteUpToDate,
                  local: remoteUpToDate ? { release: 'current' } : undefined
                }
              };
            case 'download_database':
              downloads += 1;
              localDatabaseCorrupt = false;
              return { status: { release: 'current' } };
            case 'get_database_metadata':
              assert.equal(args.path, databasePath);
              if (!hasLocalDatabase)
                throw { kind: ErrorKind.DATABASE_NOT_FOUND };
              return {
                metadata: { lastUpdate: { year: 2026, month: 7, day: 4 } }
              };
            case 'load_database':
              assert.equal(args.path, databasePath);
              if (localDatabaseCorrupt) throw { kind: ErrorKind.DATABASE_JSON };
              return { databaseVersion: '1' };
            case 'get_database_full':
              return { databaseVersion: '1', entries: [] };
            default:
              assert.fail(`Unexpected command: ${command}`);
          }
        }
      };
      globalThis.window = Object.assign(new EventTarget(), {
        __TAURI_INTERNALS__: tauri
      });
      globalThis.__TAURI_INTERNALS__ = tauri;
      t.after(() => {
        delete globalThis.window;
        delete globalThis.__TAURI_INTERNALS__;
      });

      const { initializeDatabaseState } = await vite.ssrLoadModule(
        '/src/lib/features/database/initializeDatabase.ts'
      );
      const hydratedVersions = [];
      const animeData = {
        replaceDatabaseFull: (database) =>
          hydratedVersions.push(database.databaseVersion)
      };

      for (const command of ['check_database_update', 'download_database']) {
        failedUpdateCommand = command;
        const state = await initializeDatabaseState(animeData);
        assert.equal(state.status, 'ready');
        assert.equal(state.info.lastUpdate, '2026-07-04');
        assert.equal(state.info.databaseVersion, 1n);
        assert.equal(
          state.updateWarning,
          userErrorMessage(new AppFailure(ErrorKind.DATABASE_HTTP), '')
        );
      }

      localDatabaseCorrupt = true;
      assert.equal(
        (await initializeDatabaseState(animeData)).message,
        userErrorMessage(new AppFailure(ErrorKind.DATABASE_JSON), '')
      );

      hasLocalDatabase = false;
      assert.equal(
        (await initializeDatabaseState(animeData)).message,
        userErrorMessage(new AppFailure(ErrorKind.DATABASE_HTTP), '')
      );

      hasLocalDatabase = true;
      failedUpdateCommand = null;
      remoteUpToDate = true;
      assert.equal((await initializeDatabaseState(animeData)).status, 'ready');
      assert.equal(downloads, 1);
      assert.deepEqual(hydratedVersions, [1n, 1n, 1n]);
    }
  );

  await t.test(
    'aborting a Tauri import cancels the matching native request',
    async (t) => {
      const controller = new AbortController();
      const commands = [];
      const tauri = {
        transformCallback: () => 1,
        invoke: async (name, { requestId }) => {
          commands.push([name, requestId]);
          if (name === 'fetch_source_list') {
            controller.abort();
            return { sourceVersion: '1' };
          }
        }
      };
      globalThis.window = Object.assign(new EventTarget(), {
        __TAURI_INTERNALS__: tauri
      });
      t.after(() => delete globalThis.window);
      const backend = await vite.ssrLoadModule('/src/lib/api/tauriService.ts');
      await assert.rejects(
        backend.fetchSourceList(1, '123', undefined, {
          signal: controller.signal
        }),
        { kind: ErrorKind.CANCELLED }
      );
      const id = commands[0][1];
      assert.ok(Number.isSafeInteger(id));
      assert.deepEqual(commands, [
        ['fetch_source_list', id],
        ['cancel_source_list_fetch', id]
      ]);
      await assert.rejects(
        backend.fetchSourceList(1, '123', undefined, {
          signal: controller.signal
        }),
        { kind: ErrorKind.CANCELLED }
      );
      assert.equal(commands.length, 2);
    }
  );

  await t.test(
    'Shinden retries preserve database failures and skip stale clearance',
    async (t) => {
      let rejectedByShinden = false;
      const tauri = {
        transformCallback: () => 1,
        invoke: async (command) => {
          assert.equal(command, 'fetch_source_list');
          if (rejectedByShinden) throw { kind: ErrorKind.CLOUDFLARE_CHALLENGE };
          return { sourceVersion: '1' };
        }
      };
      globalThis.window = Object.assign(new EventTarget(), {
        __TAURI_INTERNALS__: tauri
      });
      globalThis.__TAURI_INTERNALS__ = tauri;
      t.after(() => {
        delete globalThis.window;
        delete globalThis.__TAURI_INTERNALS__;
      });

      const { createSourceImportController } = await vite.ssrLoadModule(
        '/src/lib/features/source/sourceImportController.svelte.ts'
      );
      let challengeCount = 0;
      let appliedSavedClearance = 0;
      const databaseMessage = 'Plik bazy anime jest uszkodzony.';
      const controller = createSourceImportController({
        animeData: {},
        workspace: {},
        notifications: { error: () => {} },
        waitForReadyDatabase: async () => ({
          status: 'error',
          message: databaseMessage
        }),
        applySavedShindenVerification: async () => {
          appliedSavedClearance += 1;
        },
        onShindenChallenge: () => {
          challengeCount += 1;
        }
      });
      const user = { provider: 1, user: '123' };

      assert.equal(
        await controller.loadParsedSourceUser('shinden', '123', user, {
          afterVerification: true
        }),
        'failed'
      );
      assert.equal(controller.state.message, databaseMessage);
      assert.equal(appliedSavedClearance, 0);
      assert.equal(challengeCount, 0);

      rejectedByShinden = true;
      assert.equal(
        await controller.loadParsedSourceUser('shinden', '123', user),
        'challenge'
      );
      assert.equal(appliedSavedClearance, 1);
      assert.equal(challengeCount, 1);
    }
  );

  await t.test(
    'scraped imports use the database refreshed during fetch',
    async (t) => {
      let databaseVersion = 1n;
      let databaseChecks = 0;
      let activations = 0;
      const tauri = {
        transformCallback: () => 1,
        invoke: async (command) => {
          switch (command) {
            case 'fetch_source_list':
              assert.equal(databaseChecks, 1);
              databaseVersion = 2n;
              return { sourceVersion: '1' };
            case 'get_source_full':
              return { sourceVersion: '1', entries: [] };
            case 'match_source_list':
              return { sourceVersion: '1', databaseVersion: '2', results: [] };
            case 'get_source_ids':
              return { sourceVersion: '1', ids: [] };
            default:
              assert.fail(`Unexpected command: ${command}`);
          }
        }
      };
      globalThis.window = Object.assign(new EventTarget(), {
        __TAURI_INTERNALS__: tauri
      });
      globalThis.__TAURI_INTERNALS__ = tauri;
      t.after(() => {
        delete globalThis.window;
        delete globalThis.__TAURI_INTERNALS__;
      });

      const { createSourceImportController } = await vite.ssrLoadModule(
        '/src/lib/features/source/sourceImportController.svelte.ts'
      );
      const controller = createSourceImportController({
        animeData: { replaceSourceFull: () => {} },
        workspace: {
          activate: () => {
            activations += 1;
          }
        },
        notifications: {
          success: () => {},
          error: (_, message) => assert.fail(message)
        },
        waitForReadyDatabase: async () => {
          databaseChecks += 1;
          return { status: 'ready', info: { databaseVersion } };
        },
        applySavedShindenVerification: async () => {},
        onShindenChallenge: () => assert.fail('Unexpected Shinden challenge')
      });
      const user = {
        provider: 2,
        user: 'example',
        manualOverrideScopeKey: 'anime-zone:example'
      };
      assert.equal(
        await controller.loadParsedSourceUser('anime-zone', 'example', user),
        'loaded'
      );
      assert.equal(databaseChecks, 2);
      assert.equal(activations, 1);
    }
  );

  await t.test(
    'a batch progress update displays the count and recent titles together',
    async () => {
      const { toSourceFetchProgress } = await vite.ssrLoadModule(
        '/src/lib/api/mapping.ts'
      );
      const { createSourceImportProgressController } = await vite.ssrLoadModule(
        '/src/lib/features/source/sourceImportProgressController.svelte.ts'
      );
      const { SourceFetchPhase, SourceFetchProgressSchema } =
        await vite.ssrLoadModule(
          '/src/lib/gen/shinden_to_anilist/v1/source_pb.ts'
        );
      const recentTitles = [
        'Title 496',
        'Title 497',
        'Title 498',
        'Title 499',
        'Title 500'
      ];
      const update = {
        provider: 2,
        phase: SourceFetchPhase.FETCHING_DETAILS,
        current: 500n,
        total: 1000n,
        latestTitle: recentTitles.at(-1),
        recentTitles
      };
      for (const response of [
        create(SourceFetchProgressSchema, update),
        { ...update, current: '500', total: '1000' }
      ]) {
        const progress = { ...toSourceFetchProgress(response), startedAt: 0 };
        const controller = createSourceImportProgressController({
          getProviderLabel: () => 'AnimeZone',
          getProgress: () => progress
        });
        assert.equal(controller.progressCountText, '500 / 1000');
        assert.deepEqual(
          controller.recentTitleRows.map(({ title }) => title),
          recentTitles
        );
      }
    }
  );

  await t.test(
    'rapid reopening cancels a context menu’s pending close',
    async (t) => {
      const { contextMenu, openContextMenu, closeContextMenu } =
        await vite.ssrLoadModule(
          '/src/lib/components/workspace/contextMenuState.svelte.ts'
        );
      t.mock.timers.enable({ apis: ['setTimeout'] });
      const open = (label) => {
        openContextMenu({
          items: [{ id: 'copy', label, onSelect: () => {} }],
          x: 10,
          y: 20
        });
      };

      open('First title');
      closeContextMenu();
      t.mock.timers.tick(60);
      open('Second title');
      t.mock.timers.tick(120);
      assert.equal(contextMenu.status, 'open');
      assert.equal(contextMenu.items[0].label, 'Second title');

      closeContextMenu();
      t.mock.timers.tick(60);
      closeContextMenu();
      t.mock.timers.tick(60);
      assert.equal(contextMenu.status, 'closed');
    }
  );

  await t.test('AnimeZone accepts new and legacy profile links', async () => {
    const { providerFromInput, parseSourceUser } = await vite.ssrLoadModule(
      '/src/lib/features/source/providers.ts'
    );
    for (const url of [
      'https://animezone.pl/pl/profile/JestemOtaku/list/rated?page=2',
      'https://animezone.pl/en/profile/JestemOtaku',
      'https://www.animezone.pl/user/JestemOtaku/rated'
    ]) {
      assert.equal(providerFromInput(url), 'anime-zone');
      assert.equal(parseSourceUser('anime-zone', url).user, 'JestemOtaku');
    }
  });

  await t.test(
    'status review exports manual and fallback choices through Tauri',
    async (t) => {
      const { WatchStatus } = await vite.ssrLoadModule(
        '/src/lib/gen/shinden_to_anilist/v1/common_pb.ts'
      );
      const { createWorkspaceController } = await vite.ssrLoadModule(
        '/src/lib/features/workspace/workspaceController.svelte.ts'
      );
      const requests = [];
      const tauri = {
        invoke: async (command, args) => {
          if (command === 'app_paths')
            return { export: '/tmp/status-review.xml' };
          if (command === 'plugin:dialog|save') return '/tmp/status-review.xml';
          assert.equal(command, 'export_xml');
          requests.push(args.matches);
          return { sourceVersion: '1', path: '/tmp/status-review.xml' };
        }
      };
      globalThis.window = Object.assign(new EventTarget(), {
        __TAURI_INTERNALS__: tauri
      });
      globalThis.__TAURI_INTERNALS__ = tauri;
      t.after(() => {
        delete globalThis.window;
        delete globalThis.__TAURI_INTERNALS__;
      });

      const workspace = createWorkspaceController({
        databaseVersion: 1n,
        getDatabaseEntry: (id) => ({ id }),
        getShindenEntry: (id) => ({
          id,
          watchStatus:
            id === 9n ? WatchStatus.WATCHING : WatchStatus.UNSPECIFIED
        })
      });
      const ids = [7n, 8n, 9n];
      const activation = {
        provider: 'ogladaj-anime',
        query: '123',
        manualOverrideScopeKey: 'status-review',
        entryIdsByView: { all: ids, automatic: ids, manual: [], ignored: [] },
        matchResult: {
          sourceVersion: 1n,
          databaseVersion: 1n,
          entries: ids.map((shindenId) => ({
            shindenId,
            result: { winner: { id: shindenId + 10n }, top: [] }
          }))
        }
      };
      workspace.activate(activation);
      assert.equal(workspace.unknownWatchStatusEntries.length, 2);
      assert.equal(workspace.skippedWatchStatusCount, 2);

      workspace.setFallbackWatchStatus(WatchStatus.PLAN_TO_WATCH);
      workspace.setWatchStatusOverride(7n, WatchStatus.COMPLETED);
      workspace.setWatchStatusOverride(9n, WatchStatus.DROPPED);
      assert.equal(workspace.skippedWatchStatusCount, 0);
      await workspace.exportCurrentSelections();
      assert.deepEqual(
        requests[0].map(({ watchStatus }) => watchStatus),
        [WatchStatus.COMPLETED, WatchStatus.PLAN_TO_WATCH, undefined]
      );

      workspace.setWatchStatusOverride(7n, null);
      await workspace.exportCurrentSelections();
      assert.equal(requests[1][0].watchStatus, WatchStatus.PLAN_TO_WATCH);

      workspace.activate(activation);
      assert.equal(workspace.fallbackWatchStatus, null);
      await workspace.exportCurrentSelections();
      assert.equal(requests[2].length, 1);
      assert.equal(workspace.exportState.exportedCount, 1);

      workspace.setManualOverride(7n, 99n);
      workspace.setIgnored(8n, true);
      workspace.setWatchStatusOverride(7n, WatchStatus.COMPLETED);
      workspace.setFallbackWatchStatus(WatchStatus.ON_HOLD);
      assert.equal(workspace.hasWatchStatusSelections, true);

      workspace.resetWatchStatusSelections();
      assert.deepEqual(workspace.watchStatusOverrides, {});
      assert.equal(workspace.fallbackWatchStatus, null);
      assert.equal(workspace.hasWatchStatusSelections, false);
      assert.equal(workspace.manualOverrides['7'], 99n);
      assert.equal(workspace.ignoredEntryIds['8'], true);

      workspace.setWatchStatusOverride(7n, WatchStatus.COMPLETED);
      workspace.setFallbackWatchStatus(WatchStatus.ON_HOLD);
      workspace.clearListOverrides();
      assert.deepEqual(workspace.manualOverrides, {});
      assert.deepEqual(workspace.ignoredEntryIds, {});
      assert.deepEqual(workspace.watchStatusOverrides, {});
      assert.equal(workspace.fallbackWatchStatus, null);
    }
  );

  await t.test(
    'workspace export transmits the resolved status over protobuf',
    async (t) => {
      const { ExportXmlRequestSchema, ExportXmlResponseSchema } =
        await vite.ssrLoadModule(
          '/src/lib/gen/shinden_to_anilist/v1/service_pb.ts'
        );
      const { WatchStatus } = await vite.ssrLoadModule(
        '/src/lib/gen/shinden_to_anilist/v1/common_pb.ts'
      );
      t.mock.method(globalThis, 'fetch', async (url, options) => {
        assert.match(String(url), /\/ExportWorkspaceXml$/);
        const requestBytes = new Uint8Array(
          await new Response(options.body).arrayBuffer()
        );
        const request = fromBinary(
          ExportXmlRequestSchema,
          requestBytes.subarray(5)
        );
        assert.equal(request.matches[0].watchStatus, WatchStatus.ON_HOLD);
        const response = toBinary(
          ExportXmlResponseSchema,
          create(ExportXmlResponseSchema, {
            sourceVersion: 1n,
            path: '/tmp/export.xml'
          })
        );
        const messageFrame = Buffer.alloc(5);
        messageFrame.writeUInt32BE(response.length, 1);
        const trailers = Buffer.from('grpc-status: 0\r\n');
        const trailerFrame = Buffer.alloc(5);
        trailerFrame[0] = 0x80;
        trailerFrame.writeUInt32BE(trailers.length, 1);
        return new Response(
          Buffer.concat([messageFrame, response, trailerFrame, trailers]),
          {
            headers: { 'content-type': 'application/grpc-web+proto' }
          }
        );
      });
      await grpc.exportXml(
        [{ sourceId: 7n, databaseId: 17n, watchStatus: WatchStatus.ON_HOLD }],
        '/tmp/export.xml',
        {
          sourceVersion: 1n,
          databaseVersion: 1n
        }
      );
    }
  );

  await t.test(
    'list navigation waits for the requested entry and drops superseded searches',
    async (t) => {
      const searches = [];
      const tauri = {
        invoke(command, args) {
          assert.equal(command, 'fuzzy_match');
          const { promise, resolve } = Promise.withResolvers();
          searches.push({ id: args.sourceId, finish: resolve });
          return promise;
        }
      };
      globalThis.window = Object.assign(new EventTarget(), {
        __TAURI_INTERNALS__: tauri
      });
      globalThis.__TAURI_INTERNALS__ = tauri;
      t.after(() => {
        delete globalThis.window;
        delete globalThis.__TAURI_INTERNALS__;
      });

      const { createWorkspaceController } = await vite.ssrLoadModule(
        '/src/lib/features/workspace/workspaceController.svelte.ts'
      );
      const entryIds = [7n, 8n];
      const workspace = createWorkspaceController({
        databaseVersion: 1n,
        getDatabaseEntry: () => null,
        getShindenEntry: (id) => ({ id, title: `Tytuł ${id}` })
      });
      workspace.activate({
        provider: 'shinden',
        query: '123',
        manualOverrideScopeKey: 'list-navigation',
        entryIdsByView: {
          all: entryIds,
          manual: entryIds,
          automatic: [],
          ignored: []
        },
        matchResult: { sourceVersion: 1n, databaseVersion: 1n, entries: [] }
      });

      const first = workspace.selectEntry(7n);
      const joined = workspace.selectEntry(7n);
      assert.equal(workspace.requestedEntryId, 7n);
      assert.equal(workspace.selectedEntryId, null);
      assert.deepEqual(
        searches.map(({ id }) => id),
        ['7']
      );
      const response = { databaseVersion: '1', results: [] };
      searches[0].finish(response);
      await joined;
      assert.equal(workspace.selectedEntryId, 7n);
      await first;

      const second = workspace.selectEntry(8n);
      assert.equal(workspace.requestedEntryId, 8n);
      await workspace.selectEntry(7n);
      searches[1].finish(response);
      await second;
      assert.equal(workspace.requestedEntryId, 7n);
      assert.equal(workspace.selectedEntryId, 7n);
      assert.equal(workspace.initialMatchSearch.shindenId, 7n);
    }
  );

  await t.test(
    'database refresh replaces automatic matches before export resumes',
    async (t) => {
      let finishMatch;
      const pendingMatch = new Promise((resolve) => {
        finishMatch = resolve;
      });
      const tauri = {
        invoke: async (command) => {
          if (command === 'get_source_ids')
            return { sourceVersion: '1', ids: ['7'] };
          assert.equal(command, 'match_source_list');
          return pendingMatch;
        }
      };
      globalThis.window = Object.assign(new EventTarget(), {
        __TAURI_INTERNALS__: tauri
      });
      globalThis.__TAURI_INTERNALS__ = tauri;
      t.after(() => {
        delete globalThis.window;
        delete globalThis.__TAURI_INTERNALS__;
      });

      const { createWorkspaceController } = await vite.ssrLoadModule(
        '/src/lib/features/workspace/workspaceController.svelte.ts'
      );
      const animeData = {
        databaseVersion: 1n,
        getDatabaseEntry: (id) => ({ id }),
        getShindenEntry: () => null
      };
      const workspace = createWorkspaceController(animeData);
      workspace.activate({
        provider: 'shinden',
        query: '123',
        manualOverrideScopeKey: 'test',
        entryIdsByView: { all: [7n], automatic: [7n], manual: [], ignored: [] },
        matchResult: {
          sourceVersion: 1n,
          databaseVersion: 1n,
          entries: [{ shindenId: 7n, result: { winner: { id: 10n }, top: [] } }]
        }
      });
      assert.equal(workspace.canExport, true);
      animeData.databaseVersion = 2n;
      const refresh = workspace.refreshMatches();
      assert.equal(workspace.canExport, false);
      assert.deepEqual(workspace.entryIdsByView.automatic, []);
      finishMatch({
        sourceVersion: '1',
        databaseVersion: '2',
        results: [
          {
            sourceId: '7',
            candidates: [],
            topCandidates: [],
            winner: { id: '20', finalScore: 1 }
          }
        ]
      });
      await refresh;
      assert.equal(workspace.canExport, true);
      assert.equal(workspace.effectiveSelections[0].databaseId, 20n);
    }
  );
});
