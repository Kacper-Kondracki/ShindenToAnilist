import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  fetchPages,
  ShindenVerificationRequired
} from '../dist/shindenListProtocol.js';

test('Shinden challenge headers take precedence over HTTP errors', async () => {
  for (const [status, headers] of [
    [503, { 'CF-Mitigated': 'challenge' }],
    [403, { 'X-Sh-Turnstile': '1' }]
  ]) {
    await assert.rejects(
      fetchPages(async () => new Response('', { status, headers })),
      ShindenVerificationRequired
    );
  }

  for (const [status, code] of [
    [403, 'sourceListPrivate'],
    [404, 'sourceListNotFound'],
    [500, 'shindenHttp']
  ]) {
    await assert.rejects(
      fetchPages(async () => new Response('', { status })),
      { code, httpStatus: status }
    );
  }
});

test('Shinden uses a single request for a complete list', async () => {
  let requests = 0;
  const page = { count: 1, items: [{ titleId: 1 }] };
  const items = await fetchPages(async (limit, offset) => {
    requests += 1;
    assert.deepEqual([limit, offset], [99_999, 0]);
    return Response.json(page);
  });
  assert.equal(requests, 1);
  assert.deepEqual(items, page.items);
});

test('Shinden falls back to smaller pages and rejects incomplete data', async () => {
  const requests = [];
  const items = await fetchPages(async (limit, offset) => {
    requests.push([limit, offset]);
    return limit === 99_999
      ? new Response('', { status: 422 })
      : Response.json({ data: { count: 2, items: [{ titleId: offset + 1 }] } });
  });
  assert.deepEqual(requests, [
    [99_999, 0],
    [100, 0],
    [1, 1]
  ]);
  assert.deepEqual(items, [{ titleId: 1 }, { titleId: 2 }]);

  for (const body of [
    '{',
    '{"count":2,"items":[]}',
    '{"count":2,"items":[{"titleId":1},{"titleId":1}]}'
  ]) {
    await assert.rejects(
      fetchPages(async () => new Response(body)),
      {
        code: 'shindenJson'
      }
    );
  }
});
