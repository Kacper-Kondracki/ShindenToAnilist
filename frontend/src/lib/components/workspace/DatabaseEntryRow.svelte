<script lang="ts">
  import type { DatabaseEntry } from '../../domain/anime';
  import {
    AnimeStatus,
    AnimeType,
    Season
  } from '../../gen/shinden_to_anilist/v1/common_pb';
  import {
    formatEpisodeCount,
    formatYear,
    translateAnimeStatus,
    translateAnimeType,
    translateSeason
  } from '../../domain/animeView';
  import ContextMenu from './ContextMenu.svelte';
  import EntryRow from './EntryRow.svelte';
  import RowMetadataBadges from './RowMetadataBadges.svelte';
  import type { ContextMenuItem } from './contextMenuState.svelte';
  import type { RowMetadataBadge } from './RowMetadataBadges.svelte';
  import type { EntryRowIndicator, EntryRowTone } from './EntryRow.svelte';

  let {
    entry,
    scoreLabel,
    isSelected,
    onSelect,
    onkeydown,
    showIndicator = true,
    indicator = 'bar',
    rounded = false,
    compact = false,
    softWarning = false,
    tone: explicitTone = null,
    contextMenuItems = []
  }: {
    entry: DatabaseEntry;
    scoreLabel: string;
    isSelected: boolean;
    onSelect: () => void;
    onkeydown?: (event: KeyboardEvent) => void;
    showIndicator?: boolean;
    indicator?: EntryRowIndicator;
    rounded?: boolean;
    compact?: boolean;
    softWarning?: boolean;
    tone?: EntryRowTone | null;
    contextMenuItems?: ContextMenuItem[];
  } = $props();

  let tone = $derived<EntryRowTone>(
    explicitTone ?? (isSelected ? 'matched' : 'neutral')
  );
  let metadataItems = $derived.by<RowMetadataBadge[]>(() => {
    const items: RowMetadataBadge[] = [];

    if (entry.year !== null) {
      items.push({
        label: formatYear(entry.year),
        tone: 'year'
      });
    }

    if (
      entry.season !== Season.UNSPECIFIED &&
      entry.season !== Season.UNKNOWN
    ) {
      items.push({
        label: translateSeason(entry.season),
        tone: 'season'
      });
    }

    if (
      entry.animeType !== AnimeType.UNSPECIFIED &&
      entry.animeType !== AnimeType.UNKNOWN
    ) {
      items.push({
        label: translateAnimeType(entry.animeType),
        tone: 'anime-type'
      });
    }

    if (
      entry.status !== AnimeStatus.UNSPECIFIED &&
      entry.status !== AnimeStatus.UNKNOWN
    ) {
      items.push({
        label: translateAnimeStatus(entry.status),
        tone: 'status',
        animeStatus: entry.status
      });
    }

    return items;
  });
</script>

<ContextMenu items={contextMenuItems}>
  <EntryRow
    {tone}
    {isSelected}
    ariaLabel={`${entry.title}: ${scoreLabel}`}
    title={entry.title}
    {showIndicator}
    {indicator}
    {rounded}
    {compact}
    {softWarning}
    {onSelect}
    {onkeydown}
  >
    <h3 class="truncate text-sm font-semibold">{entry.title}</h3>
    {#if metadataItems.length > 0}
      <RowMetadataBadges items={metadataItems} />
    {/if}

    {#snippet meta()}
      <span class="text-xs font-semibold">{scoreLabel}</span>
      <span class="text-muted text-xs">
        {formatEpisodeCount(entry.episodes)} odc.
      </span>
    {/snippet}
  </EntryRow>
</ContextMenu>
