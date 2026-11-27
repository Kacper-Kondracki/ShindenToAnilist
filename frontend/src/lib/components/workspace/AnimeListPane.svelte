<script lang="ts">
  import type { Snippet } from 'svelte';
  import { VList } from 'virtua/svelte';
  import type { LoadedAnimeData } from '../../data/loadedAnimeData.svelte';
  import type { ShindenEntry, WireNumber } from '../../domain/anime';
  import { wireNumberEquals } from '../../domain/anime';
  import {
    animeListItemSize,
    type AnimeListPaneController
  } from '../../features/workspace/animeListPaneController.svelte';
  import AnimeRow from './AnimeRow.svelte';

  let {
    toolbar,
    providerLabel,
    animeData,
    listPane,
    selectedEntryId,
    onSelectEntry,
    onResetEntry,
    canResetEntry,
    onToggleIgnored
  }: {
    toolbar: Snippet;
    providerLabel: string;
    animeData: LoadedAnimeData;
    listPane: AnimeListPaneController;
    selectedEntryId: WireNumber | null;
    onSelectEntry: (entryId: WireNumber) => void | Promise<void>;
    onResetEntry: (entryId: WireNumber) => void;
    canResetEntry: (entryId: WireNumber) => boolean;
    onToggleIgnored: (entryId: WireNumber) => void;
  } = $props();

  function handleListScroll() {
    listPane.handleScroll();
  }

  function handleSelectEntry(entryId: WireNumber) {
    void onSelectEntry(entryId);
  }

  function handleResetEntry(entryId: WireNumber) {
    onResetEntry(entryId);
  }

  function handleToggleIgnored(entryId: WireNumber) {
    onToggleIgnored(entryId);
  }

  function getLoadedShindenEntry(entryId: WireNumber): ShindenEntry {
    const entry = animeData.getShindenEntry(entryId);
    if (entry === null) {
      throw new Error(`Brak wczytanego wpisu Shinden #${entryId}`);
    }

    return entry;
  }
</script>

<section class="workspace-pane" aria-label={`Lista anime z ${providerLabel}`}>
  <div class="workspace-pane-toolbar">
    {@render toolbar()}
  </div>
  <div id="anime-list-tab-panel" role="tabpanel" class="workspace-pane__body">
    {#if listPane.visibleEntryIds.length > 0}
      <VList
        bind:this={listPane.listRef}
        data={listPane.visibleEntryIds}
        itemSize={animeListItemSize}
        class="anime-list size-full"
        getKey={(entryId) => entryId.toString()}
        bufferSize={0}
        onscroll={handleListScroll}
      >
        {#snippet children(entryId, index)}
          <AnimeRow
            entry={getLoadedShindenEntry(entryId)}
            matchStatus={listPane.matchStatuses.get(entryId) ?? 'unmatched'}
            isSelected={selectedEntryId !== null &&
              wireNumberEquals(entryId, selectedEntryId)}
            striped={index % 2 === 1}
            separated={false}
            onSelect={() => handleSelectEntry(entryId)}
            onReset={() => handleResetEntry(entryId)}
            canReset={canResetEntry(entryId)}
            onToggleIgnored={() => handleToggleIgnored(entryId)}
          />
        {/snippet}
      </VList>
    {:else}
      <p class="workspace-empty text-muted text-sm font-medium">
        {listPane.emptyListText}
      </p>
    {/if}
  </div>
</section>

<style>
  .workspace-pane {
    display: flex;
    min-width: 0;
    flex-direction: column;
    overflow: hidden;
    background-color: var(--color-base-300);
  }

  .workspace-pane__body {
    display: block;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    padding: 0;
  }

  .workspace-empty {
    padding: calc(var(--spacing) * 4);
  }

  :global(.anime-list) {
    scrollbar-color: var(--color-primary) var(--color-base-300);
  }

  :global(.anime-list > *) {
    pointer-events: auto !important;
  }
</style>
