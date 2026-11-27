<script lang="ts">
  import { animeListTabs, type AnimeListTabId } from './tabs';

  let {
    activeTab,
    selectedEntryTabIds = new Set<AnimeListTabId>(),
    onSelectTab
  }: {
    activeTab: AnimeListTabId;
    selectedEntryTabIds?: ReadonlySet<AnimeListTabId>;
    onSelectTab: (tabId: AnimeListTabId) => void;
  } = $props();
</script>

<div role="tablist" class="tabs tabs-border" aria-label="Filtr listy anime">
  {#each animeListTabs as tab}
    <button
      id={`anime-list-tab-${tab.id}`}
      type="button"
      role="tab"
      class:tab-active={activeTab === tab.id}
      class:tab--selected-entry={selectedEntryTabIds.has(tab.id)}
      class="tab"
      aria-selected={activeTab === tab.id}
      aria-controls="anime-list-tab-panel"
      aria-label={selectedEntryTabIds.has(tab.id)
        ? `${tab.label}, zawiera zaznaczony wpis`
        : tab.label}
      onclick={() => onSelectTab(tab.id)}
    >
      <span class="tab-label">{tab.label}</span>
    </button>
  {/each}
</div>

<style>
  .tabs {
    display: flex;
    min-width: 0;
    flex: 0 1 auto;
    flex-wrap: nowrap;
    overflow-x: clip;
    overflow-y: hidden;
  }

  .tab:last-child {
    flex-shrink: 0;
  }

  .tab {
    min-width: 0;
    overflow: hidden;
    flex: 0 1 auto;
  }

  .tab-label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tab--selected-entry {
    --tab-border-color: color-mix(
      in oklab,
      var(--color-primary) 60%,
      transparent
    );
  }

  @media (width < 38rem) {
    .tab {
      padding-inline: calc(var(--spacing) * 1.5);
      font-size: 0.75rem;
    }
  }
</style>
