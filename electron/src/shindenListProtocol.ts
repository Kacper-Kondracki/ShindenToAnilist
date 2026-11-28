import type { ShindenImportError } from './ipcTypes.js';

const initialLimit = 99_999;
const fallbackLimit = 100;

type ListPage = {
  items?: unknown;
  count?: unknown;
};

export class ShindenVerificationRequired extends Error {}

export class ShindenImportFailure extends Error {
  readonly code: ShindenImportError;

  constructor(
    code: ShindenImportError,
    message: string,
    options?: ErrorOptions & { httpStatus?: number }
  ) {
    super(message, options);
    this.code = code;
    this.httpStatus = options?.httpStatus;
  }

  readonly httpStatus: number | undefined;
}

export async function fetchPages(
  getPage: (limit: number, offset: number) => Promise<Response>
): Promise<unknown[]> {
  const items: unknown[] = [];
  const seenIds = new Set<number>();
  let limit = initialLimit;
  let total: number | undefined;

  while (true) {
    const response = await getPage(limit, items.length);
    if (
      needsVerification(response.status, (name) => response.headers.get(name))
    ) {
      void response.body?.cancel().catch(() => {});
      throw new ShindenVerificationRequired();
    }
    if (!response.ok) {
      void response.body?.cancel().catch(() => {});
      if (
        limit === initialLimit &&
        items.length === 0 &&
        (response.status === 400 || response.status === 422)
      ) {
        limit = fallbackLimit;
        continue;
      }
      throw listHttpFailure(response.status);
    }

    let payload:
      | (ListPage & { success?: unknown; result?: ListPage; data?: ListPage })
      | null;
    try {
      payload = (await response.json()) as typeof payload;
    } catch (cause) {
      if (!(cause instanceof SyntaxError)) throw cause;
      throw new ShindenImportFailure(
        'shindenJson',
        'Shinden list response was not JSON'
      );
    }
    if (payload?.success === false || payload?.success === 0) {
      throw new ShindenImportFailure(
        'shindenApi',
        'Shinden rejected the list request'
      );
    }

    const page = payload?.result ?? payload?.data ?? payload;
    const count = page?.count;
    if (
      !Array.isArray(page?.items) ||
      typeof count !== 'number' ||
      !Number.isSafeInteger(count) ||
      count < items.length + page.items.length ||
      (total !== undefined && count !== total) ||
      (page.items.length === 0 && items.length < count)
    ) {
      throw new ShindenImportFailure(
        'shindenJson',
        'Incomplete or inconsistent Shinden list response'
      );
    }

    for (const item of page.items) {
      const id: unknown = item?.titleId;
      if (
        typeof id !== 'number' ||
        !Number.isSafeInteger(id) ||
        seenIds.has(id)
      ) {
        throw new ShindenImportFailure(
          'shindenJson',
          'Invalid or repeated entry in Shinden list'
        );
      }
      seenIds.add(id);
      items.push(item);
    }

    if (items.length === count) return items;
    total = count;
    limit = page.items.length;
  }
}

export function needsVerification(
  status: number,
  header: (name: string) => string | null
) {
  return (
    header('cf-mitigated')?.trim().toLowerCase() === 'challenge' ||
    (status === 403 && header('x-sh-turnstile')?.trim() === '1')
  );
}

export function listHttpFailure(status: number) {
  const code =
    status === 403
      ? 'sourceListPrivate'
      : status === 404
        ? 'sourceListNotFound'
        : 'shindenHttp';
  return new ShindenImportFailure(code, `Shinden list HTTP ${status}`, {
    httpStatus: status
  });
}
