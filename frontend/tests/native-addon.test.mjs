import assert from 'node:assert/strict';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { create, fromBinary, toBinary } from '@bufbuild/protobuf';
import { createServer } from 'vite';

test('native addon loads database snapshots and streams protobuf over Node-API', async (t) => {
  const dir = await mkdtemp(join(tmpdir(), 'shinden-native-test-'));
  const vite = await createServer({
    root: fileURLToPath(new URL('..', import.meta.url)),
    configFile: false,
    optimizeDeps: { noDiscovery: true },
    environments: { ssr: { optimizeDeps: { noDiscovery: true } } },
    server: { middlewareMode: true, ws: false, watch: null }
  });
  t.after(async () => {
    await vite.close();
    await rm(dir, { recursive: true, force: true });
  });

  const { ShindenToAnilistService } = await vite.ssrLoadModule(
    '/src/lib/gen/shinden_to_anilist/v1/service_pb.ts'
  );
  const { AppErrorSchema, ErrorKind } = await vite.ssrLoadModule(
    '/src/lib/gen/shinden_to_anilist/v1/error_pb.ts'
  );
  const { AnimeType } = await vite.ssrLoadModule(
    '/src/lib/gen/shinden_to_anilist/v1/common_pb.ts'
  );
  const methods = ShindenToAnilistService.method;
  const addon =
    process.argv[2] ??
    fileURLToPath(
      new URL(
        '../../electron/build/native/shinden_to_anilist.node',
        import.meta.url
      )
    );
  process.env.XDG_STATE_HOME = dir;
  const { NativeService } = createRequire(import.meta.url)(resolve(addon));
  const service = new NativeService();
  const encode = (method, fields) =>
    Buffer.from(toBinary(method.input, create(method.input, fields)));
  const call = async (method, fields) => {
    const reply = await service.call(method.name, encode(method, fields));
    assert.equal(reply.isError, false);
    return fromBinary(method.output, reply.data);
  };
  const open = (method, fields) =>
    service.openStream(method.name, encode(method, fields));
  const verifyFailure = async (method, fields, kind) => {
    const reply = await service.call(method.name, encode(method, fields));
    assert.equal(reply.isError, true);
    assert.equal(fromBinary(AppErrorSchema, reply.data).kind, kind);
  };
  const read = async (stream, method) => {
    const reply = await stream.next();
    if (reply == null) return null;
    assert.equal(reply.isError, false);
    return fromBinary(method.output, reply.data);
  };

  const failure = await service.call(
    methods.getDatabaseIds.name,
    Buffer.alloc(0)
  );
  assert.equal(failure.isError, true);
  assert.equal(
    fromBinary(AppErrorSchema, failure.data).kind,
    ErrorKind.DATABASE_NOT_LOADED
  );

  const maxId = (1n << 64n) - 1n;
  const path = join(dir, 'database.jsonl');
  const header = JSON.stringify({ lastUpdate: '2026-11-01' });
  function entry(id, metadata = {}) {
    return JSON.stringify({
      sources: id === undefined ? [] : [`https://myanimelist.net/anime/${id}`],
      title: `Anime ${id ?? 'without MAL ID'}`,
      type: 'TV',
      episodes: 12,
      status: 'FINISHED',
      animeSeason: { season: 'UNDEFINED' },
      picture: '',
      thumbnail: '',
      synonyms: [],
      studios: [],
      producers: [],
      relatedAnime: [],
      tags: [],
      ...metadata
    });
  }
  await writeFile(
    path,
    [
      header,
      entry(1, { title: 'Subtype Example' }),
      entry(2, { title: 'Subtype Example', type: 'UNKNOWN' }),
      ...Array.from({ length: 498 }, (_, i) => entry(i + 3)),
      entry(maxId),
      ''
    ].join('\n')
  );
  const { databaseVersion } = await call(methods.loadDatabase, { path });
  assert.equal(databaseVersion, 1n);
  const full = open(methods.getDatabaseFull);
  const first = await read(full, methods.getDatabaseFull);
  const last = await read(full, methods.getDatabaseFull);
  assert.equal(first.entries.length, 500);
  assert.equal(last.entries.length, 1);
  assert.equal(last.entries[0].id, maxId);
  assert.equal(first.databaseVersion, databaseVersion);
  assert.equal(last.databaseVersion, databaseVersion);
  assert.equal(await read(full, methods.getDatabaseFull), null);

  const exportPath = join(dir, 'export.xml');
  await writeFile(exportPath, 'existing export');
  await verifyFailure(
    methods.exportWorkspaceXml,
    {
      path: exportPath,
      expectedSourceVersion: 1n,
      expectedDatabaseVersion: databaseVersion
    },
    ErrorKind.SOURCE_LIST_CHANGED
  );
  await verifyFailure(
    methods.exportWorkspaceXml,
    {
      path: exportPath,
      expectedSourceVersion: 0n,
      expectedDatabaseVersion: databaseVersion + 1n
    },
    ErrorKind.DATABASE_CHANGED
  );
  assert.equal(await readFile(exportPath, 'utf8'), 'existing export');

  await verifyFailure(
    methods.setShindenCloudflareClearance,
    {
      clearance: {
        userAgent: 'malformed\nagent',
        cfClearance: 'synthetic',
        domain: 'lista.shinden.pl',
        path: '/'
      }
    },
    ErrorKind.CLEARANCE_INVALID
  );

  const cancelled = open(methods.getDatabaseFull);
  assert.equal(
    (await read(cancelled, methods.getDatabaseFull)).entries.length,
    500
  );
  cancelled.close();
  assert.equal(await read(cancelled, methods.getDatabaseFull), null);

  const invalid = open(methods.fetchSourceList, {});
  const error = await invalid.next();
  assert.equal(error.isError, true);
  assert.equal(
    fromBinary(AppErrorSchema, error.data).kind,
    ErrorKind.INVALID_SOURCE
  );
  assert.equal(await read(invalid, methods.fetchSourceList), null);

  const importedList = Buffer.from(
    JSON.stringify({
      success: true,
      message: '',
      result: {
        items: [
          {
            titleId: 101,
            title: 'Subtype Example',
            titleType: 'Anime',
            animeType: 'TV',
            premiereDate: '2020-04-01'
          },
          { titleId: 102, titleType: 'Movie' },
          { titleId: 103, title: 'Subtype Example', titleType: 'Anime' }
        ].map((entry) => ({
          title: 'Anime 1',
          titleStatus: 'Finished Airing',
          episodes: 12,
          isFavourite: 0,
          watchStatus: 'completed',
          watchedEpisodesCnt: '12',
          rateTotal: 8,
          ...entry
        }))
      }
    })
  );
  const imported = service.openStream('ImportShindenList', importedList);
  const completion = await read(imported, methods.fetchSourceList);
  assert.equal(completion.done, true);
  assert.equal(completion.progress.total, 3n);
  assert.equal(await read(imported, methods.fetchSourceList), null);

  const source = await read(open(methods.getSourceFull), methods.getSourceFull);
  assert.equal(source.sourceVersion, completion.sourceVersion);
  assert.deepEqual(
    source.entries.map(({ animeType }) => animeType),
    [AnimeType.TV, AnimeType.MOVIE, AnimeType.UNKNOWN]
  );
  const matched = await read(
    open(methods.matchSourceList),
    methods.matchSourceList
  );
  assert.equal(matched.sourceVersion, completion.sourceVersion);
  assert.equal(matched.results.length, 3);
  const knownSubtype = matched.results.find(
    ({ sourceId }) => sourceId === 101n
  );
  assert.equal(knownSubtype.winner?.id, 1n);
  const missingSubtype = matched.results.find(
    ({ sourceId }) => sourceId === 103n
  );
  const [tv, unknown] = [1n, 2n].map((id) =>
    missingSubtype.candidates.find((candidate) => candidate.id === id)
  );
  assert.equal(tv.finalScore, unknown.finalScore);
  assert.equal(missingSubtype.winner, undefined);

  const exportRequest = {
    path: exportPath,
    expectedSourceVersion: matched.sourceVersion,
    expectedDatabaseVersion: matched.databaseVersion,
    matches: [{ sourceId: 101n, databaseId: 1n, watchStatus: 2 }]
  };
  for (const field of ['expectedSourceVersion', 'expectedDatabaseVersion']) {
    await assert.rejects(
      service.call(
        methods.exportWorkspaceXml.name,
        encode(methods.exportWorkspaceXml, {
          ...exportRequest,
          [field]: undefined
        })
      ),
      /requires source and database versions/
    );
  }
  assert.equal(await readFile(exportPath, 'utf8'), 'existing export');
  await call(methods.exportWorkspaceXml, exportRequest);
  const exported = await readFile(exportPath, 'utf8');
  assert.match(exported, /<series_animedb_id>1<\/series_animedb_id>/);

  const badList = service.openStream('ImportShindenList', Buffer.from('{'));
  const badReply = await badList.next();
  assert.equal(badReply.isError, true);
  assert.equal(
    fromBinary(AppErrorSchema, badReply.data).kind,
    ErrorKind.SHINDEN_JSON
  );
  const cancelledList = service.openStream('ImportShindenList', importedList);
  cancelledList.close();
  assert.equal(await cancelledList.next(), null);
  const index = await call(methods.getSourceIds);
  assert.equal(index.sourceVersion, completion.sourceVersion);
  assert.deepEqual(index.ids, [101n, 102n, 103n]);

  await writeFile(path, [header, entry()].join('\n'));
  const emptyVersion = (await call(methods.loadDatabase, { path }))
    .databaseVersion;
  await verifyFailure(
    methods.exportWorkspaceXml,
    exportRequest,
    ErrorKind.DATABASE_CHANGED
  );
  assert.equal(await readFile(exportPath, 'utf8'), exported);
  const empty = open(methods.getDatabaseFull);
  const emptyBatch = await read(empty, methods.getDatabaseFull);
  assert.equal(emptyBatch.databaseVersion, emptyVersion);
  assert.deepEqual(emptyBatch.entries, []);
  assert.equal(await read(empty, methods.getDatabaseFull), null);
});
