<script lang="ts">
  import type { SourceEntry } from '../../domain/anime';
  import {
    formatPremiereDate,
    translateAnimeStatus,
    translateAnimeType
  } from '../../domain/animeView';
  import {
    AnimeStatus,
    AnimeType
  } from '../../gen/shinden_to_anilist/v1/common_pb';
  import RowMetadataBadges, {
    type RowMetadataBadge
  } from './RowMetadataBadges.svelte';

  let { entry }: { entry: SourceEntry } = $props();

  let items = $derived.by(() => {
    const badges: RowMetadataBadge[] = [];
    const date = entry.premiereDate
      ? formatPremiereDate(entry.premiereDate)
      : entry.year?.toString();

    if (date) {
      badges.push({ label: date, tone: 'year' });
    }
    if (
      entry.animeType !== AnimeType.UNSPECIFIED &&
      entry.animeType !== AnimeType.UNKNOWN
    ) {
      badges.push({
        label: translateAnimeType(entry.animeType),
        tone: 'anime-type'
      });
    }
    if (
      entry.animeStatus !== AnimeStatus.UNSPECIFIED &&
      entry.animeStatus !== AnimeStatus.UNKNOWN
    ) {
      badges.push({
        label: translateAnimeStatus(entry.animeStatus),
        tone: 'status',
        animeStatus: entry.animeStatus
      });
    }

    return badges;
  });
</script>

{#if items.length > 0}
  <RowMetadataBadges {items} />
{/if}
