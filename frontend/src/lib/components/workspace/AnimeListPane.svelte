<script lang="ts">
  import { tick, type Snippet } from 'svelte';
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
    getRequestedEntryId,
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
    getRequestedEntryId: () => WireNumber | null;
    onSelectEntry: (entryId: WireNumber) => void | Promise<void>;
    onResetEntry: (entryId: WireNumber) => void;
    canResetEntry: (entryId: WireNumber) => boolean;
    onToggleIgnored: (entryId: WireNumber) => void;
  } = $props();

  let listPanel: HTMLDivElement;
  let hasSelectionInTab = $derived(
    selectedEntryId !== null &&
      listPane.visibleEntryIds.some((id) => id === selectedEntryId)
  );

  export function focusList() {
    const index = requestedEntryIndex();
    if (index >= 0)
      listPane.listRef?.scrollToIndex(index, { align: 'nearest' });

    if (getRequestedEntryId() === selectedEntryId && focusSelectedRow()) return;
    listPanel.focus({ preventScroll: true });
  }

  function requestedEntryIndex() {
    const entryId = getRequestedEntryId();
    return entryId === null
      ? -1
      : listPane.visibleEntryIds.findIndex((id) =>
          wireNumberEquals(id, entryId)
        );
  }

  function focusSelectedRow() {
    const row = listPanel.querySelector<HTMLButtonElement>(
      '.entry-row[aria-pressed="true"]'
    );
    row?.focus({ preventScroll: true });
    return document.activeElement === row;
  }

  async function handleListKeydown(event: KeyboardEvent) {
    if (
      event.defaultPrevented ||
      event.isComposing ||
      event.altKey ||
      event.ctrlKey ||
      event.metaKey ||
      event.shiftKey ||
      (event.key !== 'ArrowUp' && event.key !== 'ArrowDown')
    )
      return;

    const index = requestedEntryIndex();
    const nextIndex =
      index < 0 ? 0 : index + (event.key === 'ArrowDown' ? 1 : -1);
    const entryId = listPane.visibleEntryIds[nextIndex];
    event.preventDefault();
    if (entryId === undefined) return;

    listPanel.focus({ preventScroll: true });
    listPane.listRef?.scrollToIndex(nextIndex, { align: 'nearest' });
    await onSelectEntry(entryId);
    await tick();

    if (
      document.activeElement === listPanel &&
      selectedEntryId !== null &&
      wireNumberEquals(selectedEntryId, entryId) &&
      getRequestedEntryId() === selectedEntryId
    ) {
      focusSelectedRow();
    }
  }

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
  <div
    id="anime-list-tab-panel"
    role="tabpanel"
    tabindex="0"
    aria-labelledby={`anime-list-tab-${listPane.activeTab}`}
    aria-keyshortcuts="ArrowUp ArrowDown ArrowRight"
    class="workspace-pane__body"
    class:workspace-pane__body--no-selection={!hasSelectionInTab}
    bind:this={listPanel}
    onkeydown={handleListKeydown}
  >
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

  .workspace-pane__body:focus-visible {
    outline: none;
  }

  .workspace-pane__body--no-selection:focus-visible {
    outline: 2px solid var(--color-primary);
    outline-offset: -2px;
  }

  .workspace-pane__body:focus-visible :global(.entry-row[aria-pressed='true']) {
    outline: 1px solid
      color-mix(in oklab, var(--entry-row-indicator-color) 80%, white);
    outline-offset: -1px;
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
