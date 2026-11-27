import {
  AnimeStatus,
  AnimeType,
  Season,
  WatchStatus
} from '../gen/shinden_to_anilist/v1/common_pb';
import type { DatabaseState } from './anime';

const missingValueText = 'Brak danych';

const abbreviatedPremiereMonthLabels = [
  'sty',
  'lut',
  'mar',
  'kwi',
  'maj',
  'cze',
  'lip',
  'sie',
  'wrz',
  'paź',
  'lis',
  'gru'
];

const animeTypeLabels: Record<AnimeType, string> = {
  [AnimeType.UNSPECIFIED]: missingValueText,
  [AnimeType.TV]: 'Serial TV',
  [AnimeType.MOVIE]: 'Film',
  [AnimeType.OVA]: 'OVA',
  [AnimeType.ONA]: 'ONA',
  [AnimeType.SPECIAL]: 'Odcinek specjalny',
  [AnimeType.UNKNOWN]: 'Nieznany typ'
};

const animeStatusLabels: Record<AnimeStatus, string> = {
  [AnimeStatus.UNSPECIFIED]: missingValueText,
  [AnimeStatus.FINISHED]: 'Zakończone',
  [AnimeStatus.ONGOING]: 'Emitowane',
  [AnimeStatus.UPCOMING]: 'Zapowiedziane',
  [AnimeStatus.UNKNOWN]: 'Nieznany status'
};

const seasonLabels: Record<Season, string> = {
  [Season.UNSPECIFIED]: missingValueText,
  [Season.WINTER]: 'Zima',
  [Season.SPRING]: 'Wiosna',
  [Season.SUMMER]: 'Lato',
  [Season.FALL]: 'Jesień',
  [Season.UNKNOWN]: 'Nieznany sezon'
};

export const exportableWatchStatuses = [
  WatchStatus.WATCHING,
  WatchStatus.COMPLETED,
  WatchStatus.PLAN_TO_WATCH,
  WatchStatus.ON_HOLD,
  WatchStatus.DROPPED
] as const;

export function isExportableWatchStatus(value: unknown): value is WatchStatus {
  return exportableWatchStatuses.some((status) => status === value);
}

const watchStatusLabels: Record<WatchStatus, string> = {
  [WatchStatus.UNSPECIFIED]: missingValueText,
  [WatchStatus.DROPPED]: 'Porzucone',
  [WatchStatus.COMPLETED]: 'Obejrzane',
  [WatchStatus.WATCHING]: 'Oglądane',
  [WatchStatus.ON_HOLD]: 'Wstrzymane',
  [WatchStatus.PLAN_TO_WATCH]: 'W planach'
};

export function formatPremiereYear(premiereDate: string | null) {
  if (!premiereDate) {
    return 'Nieznany rok';
  }

  return premiereDate.slice(0, 4);
}

export function formatPremiereDate(premiereDate: string | null) {
  if (!premiereDate) {
    return 'Nieznana data';
  }

  const [yearText, monthText, dayText] = premiereDate.split('-');
  const monthLabel = abbreviatedPremiereMonthLabels[Number(monthText) - 1];

  if (!yearText || !monthLabel || !dayText) {
    return premiereDate;
  }

  return `${yearText}, ${Number(dayText)} ${monthLabel}`;
}

export function formatYear(year: number | null) {
  return year === null ? missingValueText : String(year);
}

export function formatEpisodeCount(episodeCount: number | null) {
  if (episodeCount === null || episodeCount <= 0) {
    return 'Brak';
  }

  return String(episodeCount);
}

export function formatWatchProgress(watched: number, total: number | null) {
  if (total !== null && total > 0) {
    return `${watched} / ${total} odc.`;
  }
  return watched > 0 ? `${watched} odc.` : 'Brak odc.';
}

export function formatEpisodeDuration(duration: number | null) {
  if (duration === null || duration <= 0) {
    return missingValueText;
  }

  return `${Math.ceil(duration / 60)} min`;
}

export function percentageFromRatio(ratio: number) {
  if (!Number.isFinite(ratio) || ratio <= 0) {
    return 0;
  }

  if (ratio >= 1) {
    return 100;
  }

  return Math.min(99, Math.round(ratio * 100));
}

export function formatPercentageFromRatio(ratio: number) {
  return `${percentageFromRatio(ratio)}%`;
}

export function translateAnimeType(animeType: AnimeType) {
  return animeTypeLabels[animeType] ?? missingValueText;
}

export function translateAnimeStatus(animeStatus: AnimeStatus) {
  return animeStatusLabels[animeStatus] ?? missingValueText;
}

export function translateSeason(season: Season) {
  return seasonLabels[season] ?? missingValueText;
}

export function translateWatchStatus(watchStatus: WatchStatus) {
  return watchStatusLabels[watchStatus] ?? missingValueText;
}

export function databaseStatusTitle(state: DatabaseState) {
  if (state.status === 'error') {
    return state.message;
  }

  if (state.status === 'ready') {
    return state.updateWarning === undefined
      ? state.info.path
      : `${state.updateWarning} Ponów aktualizację bazy danych.`;
  }

  return null;
}
