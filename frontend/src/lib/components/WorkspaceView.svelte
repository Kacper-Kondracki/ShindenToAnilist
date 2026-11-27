<script lang="ts">
  import type { LoadedAnimeData } from '../data/loadedAnimeData.svelte';
  import type { WireNumber } from '../domain/anime';
  import { wireNumberEquals, wireNumberKey } from '../domain/anime';
  import { createAnimeListPaneController } from '../features/workspace/animeListPaneController.svelte';
  import type { WorkspaceController } from '../features/workspace/workspaceController.svelte';
  import WorkflowHelp from './WorkflowHelp.svelte';
  import AnimeListPane from './workspace/AnimeListPane.svelte';
  import AnimeListTabs from './workspace/AnimeListTabs.svelte';
  import WorkspaceEditorPane from './workspace/WorkspaceEditorPane.svelte';
  import WorkspaceDialog from './workspace/WorkspaceDialog.svelte';
  import WatchStatusReview from './workspace/WatchStatusReview.svelte';
  import WorkspaceStatusBar from './workspace/WorkspaceStatusBar.svelte';
  import { closeContextMenu } from './workspace/contextMenuState.svelte';
  import type { AnimeListTabId } from './workspace/tabs';

  const specificTabIds = [
    'ignored',
    'manual',
    'automatic'
  ] as const satisfies readonly AnimeListTabId[];

  let {
    providerLabel,
    animeData,
    workspace
  }: {
    providerLabel: string;
    animeData: LoadedAnimeData;
    workspace: WorkspaceController;
  } = $props();

  let workflowHelp: ReturnType<typeof WorkflowHelp>;
  let watchStatusReview: ReturnType<typeof WatchStatusReview>;
  let isClearListWarningOpen = $state(false);

  function closeClearListWarning() {
    isClearListWarningOpen = false;
  }

  function confirmClearList() {
    closeClearListWarning();
    workspace.clearListOverrides();
  }

  function openWorkflowHelp() {
    workflowHelp.openHelp();
  }

  const listPane = createAnimeListPaneController({
    getEntryIdsByView: () => workspace.entryIdsByView,
    getMatchResult: () => workspace.matchResult,
    getManualOverrides: () => workspace.manualOverrides,
    getIgnoredEntryIds: () => workspace.ignoredEntryIds,
    getDisplacedAutomaticEntryIds: () => workspace.displacedAutomaticEntryIds,
    getSelectedEntryId: () => workspace.selectedEntryId
  });
  let selectedEntryTabIds = $derived.by((): ReadonlySet<AnimeListTabId> => {
    if (workspace.selectedEntryId === null) {
      return new Set<AnimeListTabId>();
    }

    const containingSpecificTabs = specificTabIds.filter((tabId) =>
      workspace.entryIdsByView[tabId].some(
        (entryId) =>
          workspace.selectedEntryId !== null &&
          wireNumberEquals(entryId, workspace.selectedEntryId)
      )
    );

    if (listPane.activeTab === 'all') {
      return new Set<AnimeListTabId>(containingSpecificTabs);
    }

    if (
      listPane.visibleEntryIds.some(
        (entryId) =>
          workspace.selectedEntryId !== null &&
          wireNumberEquals(entryId, workspace.selectedEntryId)
      )
    ) {
      return new Set<AnimeListTabId>();
    }

    const priorityTabId = containingSpecificTabs[0];
    const containingTabIds: AnimeListTabId[] =
      priorityTabId !== undefined
        ? [priorityTabId]
        : workspace.entryIdsByView.all.some(
              (entryId) =>
                workspace.selectedEntryId !== null &&
                wireNumberEquals(entryId, workspace.selectedEntryId)
            )
          ? ['all']
          : [];

    return new Set<AnimeListTabId>(containingTabIds);
  });
  let watchStatusReviewCount = $derived(
    workspace.unknownWatchStatusEntries.length
  );
  let skippedWatchStatusCount = $derived(workspace.skippedWatchStatusCount);
  let watchStatusLabel = $derived(
    `Ustaw statusy oglądania. Wpisy do sprawdzenia: ${watchStatusReviewCount}.` +
      (skippedWatchStatusCount > 0
        ? ` Wpisy bez prawidłowego statusu nie zostaną wyeksportowane (${skippedWatchStatusCount}).`
        : '')
  );
  function onReviewWatchStatuses() {
    watchStatusReview.openReview();
  }

  let hasListOverrides = $derived(
    Object.keys(workspace.manualOverrides).length > 0 ||
      Object.keys(workspace.ignoredEntryIds).length > 0 ||
      workspace.hasWatchStatusSelections
  );
  let observedSelectedEntryId = $state<WireNumber | null | undefined>(
    undefined
  );

  $effect(() => {
    const selectedEntryId = workspace.selectedEntryId;

    if (observedSelectedEntryId === undefined) {
      observedSelectedEntryId = selectedEntryId;
      return;
    }

    if (
      selectedEntryId === observedSelectedEntryId ||
      (selectedEntryId !== null &&
        observedSelectedEntryId !== null &&
        observedSelectedEntryId !== undefined &&
        wireNumberEquals(selectedEntryId, observedSelectedEntryId))
    ) {
      return;
    }

    observedSelectedEntryId = selectedEntryId;
    closeContextMenu();
  });

  function resetEntry(entryId: WireNumber) {
    workspace.resetMatchSelectorQuery(entryId);
    workspace.clearManualOverride(entryId);
  }

  function canResetEntry(entryId: WireNumber) {
    const entryKey = wireNumberKey(entryId);

    return (
      workspace.matchSelectorQueries[entryKey] !== undefined ||
      workspace.manualOverrides[entryKey] !== undefined ||
      workspace.ignoredEntryIds[entryKey] === true ||
      workspace.displacedAutomaticEntryIds[entryKey] === true
    );
  }

  function goToEntry(entryId: WireNumber) {
    listPane.revealEntry(entryId, listPane.activeTab);
    void workspace.selectEntry(entryId);
  }
</script>

<section class="grid min-h-0 flex-1 items-stretch">
  <div class="workspace-shell">
    <div class="workspace-layout">
      <AnimeListPane
        {providerLabel}
        {animeData}
        {listPane}
        selectedEntryId={workspace.selectedEntryId}
        onSelectEntry={workspace.selectEntry}
        onResetEntry={resetEntry}
        {canResetEntry}
        onToggleIgnored={workspace.setIgnored}
      >
        {#snippet toolbar()}
          <AnimeListTabs
            activeTab={listPane.activeTab}
            {selectedEntryTabIds}
            onSelectTab={listPane.selectTab}
          />
        {/snippet}
      </AnimeListPane>
      <WorkspaceEditorPane
        {animeData}
        selectedEntryId={workspace.selectedEntryId}
        selectedMatchEntry={workspace.selectedMatchEntry}
        selectedWinnerState={workspace.selectedWinnerState}
        manualOverrides={workspace.manualOverrides}
        ignoredEntryIds={workspace.ignoredEntryIds}
        displacedAutomaticEntryIds={workspace.displacedAutomaticEntryIds}
        matchSelectorQueries={workspace.matchSelectorQueries}
        winnerClaimsByDatabaseId={workspace.winnerClaimsByDatabaseId}
        initialMatchSearch={workspace.initialMatchSearch}
        onSetManualOverride={workspace.setManualOverride}
        onSetIgnored={workspace.setIgnored}
        onClearManualOverride={workspace.clearManualOverride}
        onSetMatchSelectorQuery={workspace.setMatchSelectorQuery}
        onResetMatchSelectorQuery={workspace.resetMatchSelectorQuery}
        onGoToEntry={goToEntry}
        onOpenGuide={openWorkflowHelp}
      >
        {#snippet toolbar()}
          {#if watchStatusReviewCount > 0}
            <button
              class="btn btn-soft btn-sm watch-status-button"
              class:btn-warning={skippedWatchStatusCount > 0}
              class:btn-primary={skippedWatchStatusCount === 0}
              type="button"
              aria-haspopup="dialog"
              aria-label={watchStatusLabel}
              title={watchStatusLabel}
              onclick={onReviewWatchStatuses}
            >
              <span
                class={`size-4 shrink-0 ${
                  skippedWatchStatusCount > 0
                    ? 'icon-[lucide--triangle-alert]'
                    : 'icon-[lucide--list-checks]'
                }`}
                aria-hidden="true"
              ></span>
              Ustaw statusy oglądania
              <span class="watch-status-count" aria-hidden="true">
                {watchStatusReviewCount}
              </span>
            </button>
          {/if}
          <button
            type="button"
            class="btn btn-primary btn-soft btn-sm shrink-0"
            aria-haspopup="dialog"
            onclick={openWorkflowHelp}
          >
            <span class="icon-[lucide--book-open] size-4" aria-hidden="true"
            ></span>
            Poradnik
          </button>
          <button
            type="button"
            class="btn btn-error btn-soft btn-xs reset-manual-overrides-button"
            disabled={!hasListOverrides}
            aria-haspopup="dialog"
            aria-label="Wyczyść ręczne dopasowania, ignorowane wpisy i wybrane statusy oglądania"
            title="Wyczyść ręczne dopasowania, ignorowane wpisy i wybrane statusy oglądania"
            onclick={() => (isClearListWarningOpen = true)}
          >
            <span aria-hidden="true" class="icon-[lucide--rotate-ccw] size-3.5"
            ></span>
            <span>Wyczyść listę</span>
          </button>
        {/snippet}
      </WorkspaceEditorPane>
    </div>
  </div>
</section>

<WorkspaceStatusBar
  entryIds={workspace.entryIdsByView.all}
  matchResult={workspace.matchResult}
  matchErrorMessage={workspace.matchErrorMessage}
  isMatching={workspace.isMatching}
  fetchDurationMs={workspace.fetchDurationMs}
  matchDurationMs={workspace.matchDurationMs}
  manualSelections={workspace.manualOverrides}
  ignoredEntryIds={workspace.ignoredEntryIds}
  displacedAutomaticEntryIds={workspace.displacedAutomaticEntryIds}
  exportState={workspace.exportState}
  canExport={workspace.canExport}
  skippedWatchStatusCount={workspace.skippedWatchStatusCount}
  onExport={workspace.exportCurrentSelections}
/>

<WatchStatusReview {workspace} bind:this={watchStatusReview} />
<WorkflowHelp bind:this={workflowHelp} />
<WorkspaceDialog
  open={isClearListWarningOpen}
  titleId="clear-list-warning-title"
  title="Wyczyścić zmiany na liście?"
  tone="warning"
  confirmTone="error"
  confirmLabel="Wyczyść listę"
  onCancel={closeClearListWarning}
  onConfirm={confirmClearList}
>
  <p>
    Ręczne dopasowania zostaną usunięte, ignorowane wpisy przywrócone, a wybrane
    statusy oglądania, w tym status domyślny, wyczyszczone.
  </p>
</WorkspaceDialog>

<style>
  .workspace-shell {
    display: flex;
    height: 100%;
    min-width: 0;
    min-height: 0;
    flex-direction: column;
    background-color: color-mix(
      in oklab,
      var(--color-base-content) 10%,
      transparent
    );
  }

  .watch-status-button {
    flex-shrink: 0;
    inline-size: 14rem;
    white-space: nowrap;
  }

  .watch-status-count {
    min-inline-size: 4ch;
    border-radius: var(--radius-field);
    background: color-mix(in oklab, currentColor 14%, transparent);
    padding-inline: 0.25rem;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }

  .reset-manual-overrides-button {
    margin-inline-start: auto;
    white-space: nowrap;
  }

  .workspace-layout {
    display: grid;
    flex: 1 1 auto;
    min-height: 0;
    row-gap: 2px;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    background-color: color-mix(
      in oklab,
      var(--color-base-content) 10%,
      transparent
    );
  }

  @media (width <= 48rem) {
    .workspace-layout {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: repeat(2, minmax(0, 1fr));
    }
  }
</style>
