import type { Provider } from '../config/providers';
import type {
  AnimeStatus,
  AnimeType,
  SourceProvider,
  Season,
  WatchStatus
} from '../gen/shinden_to_anilist/v1/common_pb';

export type WireNumber = bigint;
export type WireNumberKey = string;
export type WireNumberRecord<T> = Record<WireNumberKey, T>;

const U64_MAX = (1n << 64n) - 1n;

export function wireNumberKey(value: WireNumber): WireNumberKey {
  return value.toString();
}

export function wireNumberEquals(left: WireNumber, right: WireNumber) {
  return left === right;
}

export function parseWireNumber(value: unknown): WireNumber | null {
  if (typeof value === 'number') {
    return Number.isSafeInteger(value) && value >= 0 ? BigInt(value) : null;
  }

  if (typeof value !== 'string' || !/^\d+$/.test(value)) {
    return null;
  }

  const bigintValue = BigInt(value);
  if (bigintValue > U64_MAX) {
    return null;
  }

  return bigintValue;
}

export type DatabaseInfo = {
  lastUpdate: string;
  release: string;
  sha256: string;
  path: string;
  needsUpdate: boolean;
  databaseVersion: WireNumber;
};

export type SourceEntry = {
  id: WireNumber;
  provider: SourceProvider;
  title: string;
  animeStatus: AnimeStatus;
  animeType: AnimeType;
  premiereDate: string | null;
  year: number | null;
  finishDate: string | null;
  episodes: number | null;
  watchStatus: WatchStatus;
  rawWatchStatus?: string | null;
  watchedEpisodes: number;
  score: number | null;
  sourceUrl: string;
  malId: WireNumber | null;
  coverId?: number | null;
  isFavourite?: boolean;
};

export type ShindenEntry = SourceEntry;

export type ShindenCloudflareClearance = {
  userAgent: string;
  cfClearance: string;
  domain: string;
  path: string;
  expiresUnixSeconds?: number;
  capturedAtMs: number;
};

export type DatabaseEntry = {
  id: WireNumber;
  sources: string[];
  title: string;
  animeType: AnimeType;
  episodes: number;
  status: AnimeStatus;
  season: Season;
  year: number | null;
  picture: string;
  thumbnail: string;
  duration: number | null;
  synonyms: string[];
};

export type ShindenListIndex = {
  entryIds: WireNumber[];
  shindenVersion: WireNumber;
  sourceVersion?: WireNumber;
};

export type SourceListIndex = {
  entryIds: WireNumber[];
  sourceVersion: WireNumber;
  shindenVersion?: WireNumber;
};

export type ShindenListView = 'manual' | 'automatic' | 'ignored' | 'all';

export type ShindenListViews = Record<ShindenListView, WireNumber[]>;

export type SearchOptions = {
  limit?: number;
  threshold?: number;
};

export type SearchItem = {
  id: WireNumber;
  score: number;
};

export type SearchResult = {
  items: SearchItem[];
  databaseVersion: WireNumber;
};

export type ScoredCandidate = {
  id: WireNumber;
  score: number;
};

export type MatchResult = {
  items: ScoredCandidate[];
  top: ScoredCandidate[];
  winner: ScoredCandidate | null;
};

export type SourceMatchEntry = {
  sourceId: WireNumber;
  shindenId: WireNumber;
  result: MatchResult;
};

export type ShindenMatchResult = SourceMatchEntry;

export type MatchListResult = {
  entries: SourceMatchEntry[];
  total: number;
  winners: number;
  hasTop: number;
  unmatched: number;
  shindenVersion: WireNumber;
  sourceVersion?: WireNumber;
  databaseVersion: WireNumber;
};

export type MatchSelection = {
  sourceId: WireNumber;
  watchStatus?: WatchStatus;
  shindenId?: WireNumber;
  databaseId: WireNumber;
};

export type ExportSnapshot = {
  sourceVersion: WireNumber;
  databaseVersion: WireNumber;
};

export type ExportResult = {
  path: string;
  exportedCount: number;
  cancelled: boolean;
  shindenVersion: WireNumber;
};

export type LoadedUserList = {
  provider: Provider;
  query: string;
  entryIdsByView: ShindenListViews;
};

export type DatabaseState =
  | { status: 'loading' }
  | { status: 'ready'; info: DatabaseInfo; updateWarning?: string }
  | { status: 'error'; message: string };

export type SourceImportProgress = {
  phase: number;
  current: number;
  total: number;
  latestTitle: string;
  recentTitles?: string[];
  startedAt: number;
};

export type UserListRequestState =
  | { status: 'idle' }
  | {
      status: 'loading';
      provider: Provider;
      query: string;
      progress: SourceImportProgress | null;
    }
  | ({ status: 'loaded' } & LoadedUserList)
  | {
      status: 'error';
      provider: Provider;
      query: string;
      message: string;
      invalidInput: boolean;
    };

export type WorkspaceState =
  { status: 'empty' } | ({ status: 'active' } & LoadedUserList);
