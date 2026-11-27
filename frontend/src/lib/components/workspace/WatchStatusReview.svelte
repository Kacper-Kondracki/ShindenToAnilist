<script lang="ts">
  import type { SourceEntry } from '../../domain/anime';
  import { wireNumberKey } from '../../domain/anime';
  import {
    exportableWatchStatuses,
    translateWatchStatus
  } from '../../domain/animeView';
  import type { WorkspaceController } from '../../features/workspace/workspaceController.svelte';
  import {
    SourceProvider,
    WatchStatus
  } from '../../gen/shinden_to_anilist/v1/common_pb';

  import ContextMenu from './ContextMenu.svelte';
  import { copyText, openExternalUrl } from './contextMenuActions';
  import {
    closeContextMenu,
    type ContextMenuItem
  } from './contextMenuState.svelte';

  const statusColors = {
    [WatchStatus.WATCHING]: 'var(--ctp-mocha-blue)',
    [WatchStatus.COMPLETED]: 'var(--ctp-mocha-green)',
    [WatchStatus.PLAN_TO_WATCH]: 'var(--ctp-mocha-mauve)',
    [WatchStatus.ON_HOLD]: 'var(--ctp-mocha-yellow)',
    [WatchStatus.DROPPED]: 'var(--ctp-mocha-red)'
  } satisfies Record<(typeof exportableWatchStatuses)[number], string>;

  let { workspace }: { workspace: WorkspaceController } = $props();
  let dialog = $state<HTMLDialogElement>();

  export function openReview() {
    dialog?.showModal();
    focusEntry(dialog?.querySelector('.review-entry') ?? null);
  }

  function focusEntry(row: Element | null) {
    row
      ?.querySelector<HTMLButtonElement>('.review-entry-title-button')
      ?.focus();
  }

  function handleReviewKeydown(event: KeyboardEvent) {
    if (
      event.defaultPrevented ||
      event.isComposing ||
      event.altKey ||
      event.ctrlKey ||
      event.metaKey ||
      event.shiftKey
    ) {
      return;
    }

    const target = event.target;
    const row =
      target instanceof HTMLElement
        ? target.closest<HTMLElement>('.review-entry')
        : null;
    if (row === null) return;

    if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
      event.preventDefault();
      focusEntry(
        event.key === 'ArrowUp'
          ? row.previousElementSibling
          : row.nextElementSibling
      );
      return;
    }

    if (!/^[0-5]$/.test(event.key)) return;

    event.preventDefault();
    if (event.repeat) return;
    const entry =
      workspace.unknownWatchStatusEntries[Number(row.dataset.entryIndex)];
    const status = exportableWatchStatuses[Number(event.key) - 1] ?? null;
    if (entry) workspace.setWatchStatusOverride(entry.id, status);
  }

  function titleMenu(entry: SourceEntry): ContextMenuItem[] {
    return [
      {
        id: 'copy-title',
        label: 'Kopiuj tytuł',
        icon: 'icon-[lucide--copy]',
        onSelect: () => copyText(entry.title)
      },
      {
        id: 'open-source',
        label: 'Otwórz stronę źródłową',
        icon: 'icon-[lucide--external-link]',
        onSelect: () => openExternalUrl(entry.sourceUrl)
      },
      {
        id: 'copy-source',
        label: 'Kopiuj adres źródłowy',
        icon: 'icon-[lucide--link]',
        onSelect: () => copyText(entry.sourceUrl)
      },
      {
        id: 'reset-watch-status',
        label: 'Użyj statusu domyślnego',
        icon: 'icon-[lucide--rotate-ccw]',
        dividerBefore: true,
        disabled:
          workspace.watchStatusOverrides[wireNumberKey(entry.id)] === undefined,
        onSelect: () => workspace.setWatchStatusOverride(entry.id, null)
      }
    ];
  }
</script>

{#snippet statusStrip(
  label: string,
  selected: WatchStatus | null,
  accented: boolean,
  select: (status: WatchStatus | null) => void
)}
  <div
    class="status-strip"
    class:status-strip--accented={accented}
    role="group"
    aria-label={label}
  >
    {#each exportableWatchStatuses as status, index (status)}
      <button
        class="status-choice"
        type="button"
        aria-pressed={status === selected}
        aria-keyshortcuts={accented ? undefined : String(index + 1)}
        title={accented
          ? undefined
          : `${index + 1} · ${translateWatchStatus(status)}`}
        style:--status-accent={statusColors[status]}
        onclick={() => select(status === selected ? null : status)}
      >
        {translateWatchStatus(status)}
      </button>
    {/each}
  </div>
{/snippet}

{#snippet watchStatusWarning()}
  Wpisy bez prawidłowego statusu oglądania nie zostaną wyeksportowane ({workspace.skippedWatchStatusCount}).
{/snippet}

{#if workspace.unknownWatchStatusEntries.length > 0}
  <dialog
    class="modal"
    bind:this={dialog}
    onclose={closeContextMenu}
    onkeydown={handleReviewKeydown}
    aria-labelledby="watch-status-review-title"
  >
    <div class="modal-box status-review">
      <header class="review-header">
        <div>
          <h2 id="watch-status-review-title" class="text-lg font-bold">
            Status oglądania
          </h2>
          <p class="text-muted mt-1 text-sm">
            Kliknij ponownie wybrany status, aby go wyczyścić.
          </p>
          <dl
            class="mt-2 grid grid-cols-[max-content_minmax(0,1fr)] items-center gap-x-2 gap-y-1 text-xs"
          >
            <dt class="flex gap-1">
              <kbd class="kbd kbd-xs">↑</kbd><kbd class="kbd kbd-xs">↓</kbd>
            </dt>
            <dd class="text-muted">Zmień tytuł</dd>
            <dt><kbd class="kbd kbd-xs">1–5</kbd></dt>
            <dd class="text-muted">Ustaw status od lewej</dd>
            <dt><kbd class="kbd kbd-xs">0</kbd></dt>
            <dd class="text-muted">Użyj domyślnego</dd>
          </dl>
        </div>
        <button
          class="btn btn-error btn-soft btn-sm shrink-0"
          type="button"
          disabled={!workspace.hasWatchStatusSelections}
          onclick={workspace.resetWatchStatusSelections}
        >
          <span class="icon-[lucide--rotate-ccw] size-4" aria-hidden="true"
          ></span>
          Wyczyść wszystko
        </button>
      </header>

      <div class="review-body">
        <div class="fallback-shell">
          <section
            class="accent-info-panel review-fallback review-row"
            aria-labelledby="watch-status-fallback"
          >
            <div>
              <h3 id="watch-status-fallback" class="text-sm font-semibold">
                Status domyślny
              </h3>
              <p class="text-muted mt-1 text-xs">
                Używany przy eksporcie wpisów bez ręcznie wybranego statusu.
              </p>
            </div>
            {@render statusStrip(
              'Status domyślny',
              workspace.fallbackWatchStatus,
              true,
              workspace.setFallbackWatchStatus
            )}
          </section>
        </div>
        <ol
          class="review-entries"
          role="list"
          aria-label="Wpisy ze statusem do ustalenia"
          style:--review-number-width={`${String(workspace.unknownWatchStatusEntries.length).length + 1}ch`}
        >
          {#each workspace.unknownWatchStatusEntries as entry, index (entry.id)}
            <li class="review-row review-entry" data-entry-index={index}>
              <div class="review-entry-title">
                <span class="review-entry-number" aria-hidden="true">
                  {index + 1}.
                </span>
                <div class="min-w-0">
                  <ContextMenu
                    items={titleMenu(entry)}
                    ariaLabel={entry.title}
                    openOnKeyboardActivation
                  >
                    <button
                      class="review-entry-title-button block w-full cursor-context-menu truncate text-left text-sm font-medium focus-visible:underline"
                      type="button"
                      aria-haspopup="menu"
                      title={entry.title}
                    >
                      {entry.title}
                    </button>
                  </ContextMenu>
                  {#if entry.provider === SourceProvider.OGLADAJ_ANIME && entry.rawWatchStatus}
                    <p
                      class="text-muted truncate text-xs"
                      title={`Status w źródle: ${entry.rawWatchStatus}`}
                    >
                      {entry.rawWatchStatus}
                    </p>
                  {/if}
                </div>
              </div>
              {@render statusStrip(
                entry.title,
                workspace.watchStatusOverrides[wireNumberKey(entry.id)] ?? null,
                false,
                (status) => workspace.setWatchStatusOverride(entry.id, status)
              )}
            </li>
          {/each}
        </ol>
      </div>

      <form method="dialog" class="review-footer">
        <p class="text-warning flex-1 text-sm" aria-live="polite">
          {#if workspace.skippedWatchStatusCount > 0}
            {@render watchStatusWarning()}
          {/if}
        </p>
        <button class="btn btn-primary btn-sm">Gotowe</button>
      </form>
    </div>
    <form method="dialog" class="modal-backdrop" aria-hidden="true">
      <button type="submit" tabindex="-1">Zamknij przegląd statusów</button>
    </form>
  </dialog>
{/if}

<style>
  dialog,
  .status-review,
  .status-review :global(*) {
    -webkit-user-select: none;
    user-select: none;
  }

  .status-review {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto;
    width: min(66rem, 95vw);
    max-width: none;
    max-height: min(54rem, 90vh);
    overflow: hidden;
    border-radius: 1rem;
    padding: 0;
  }

  .review-fallback,
  .review-entry,
  .review-footer {
    padding: 0.75rem 1.1rem;
  }

  .review-header {
    --review-header-inset: 1.1rem;

    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 0.75rem;
    padding: var(--review-header-inset);
    padding-bottom: 0.75rem;
  }

  .review-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 27rem);
    align-items: center;
    gap: 0.85rem;
  }

  .review-fallback {
    --info-panel-accent: var(--color-primary);

    margin-inline: 0.5rem;
    box-shadow: none;
    padding: 0.6rem 0.6rem 0.6rem 0.85rem;
  }

  .review-fallback h3 {
    color: var(--color-primary);
  }

  .review-body {
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    scroll-padding-top: 4rem;
  }

  .fallback-shell {
    position: sticky;
    z-index: 1;
    top: 0;
    background: var(--color-base-100);
    padding-bottom: 0.25rem;
  }

  .review-entry:nth-child(even) {
    background: color-mix(in oklab, var(--color-base-content) 3%, transparent);
  }

  .review-entry:focus-within,
  .review-entry:hover {
    background: color-mix(in oklab, var(--color-base-content) 5%, transparent);
  }

  .review-entry-title {
    display: grid;
    min-width: 0;
    grid-template-columns: var(--review-number-width) minmax(0, 1fr);
    align-items: baseline;
    gap: 0.5rem;
  }

  .review-entry-number {
    color: color-mix(in oklab, var(--color-base-content) 58%, transparent);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
    text-align: end;
  }

  .review-entry {
    padding-block: 0.45rem;
  }

  .status-strip {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    border-radius: 999px;
    overflow: hidden;
    background: color-mix(
      in oklab,
      var(--color-base-content) 12%,
      var(--color-base-300)
    );
  }

  .status-choice {
    display: flex;
    min-width: 0;
    min-height: 2rem;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 0;
    appearance: none;
    box-shadow: none;
    background: transparent;
    padding: 0.25rem 0.12rem;
    color: color-mix(
      in oklab,
      var(--status-accent) 85%,
      var(--color-base-content)
    );
    font-size: 0.72rem;
    font-weight: 550;
    line-height: 1.1;
    cursor: pointer;
    transition:
      background-color 140ms ease,
      color 140ms ease;
  }

  .status-choice:hover {
    background: color-mix(in oklab, var(--color-base-content) 11%, transparent);
  }

  .status-choice[aria-pressed='true'] {
    background: var(--status-accent);
    color: var(--ctp-mocha-crust);
    font-weight: 700;
  }

  .status-choice:focus-visible {
    outline: 2px solid var(--status-accent);
    outline-offset: -3px;
  }

  .status-strip--accented .status-choice[aria-pressed='false'] {
    background: color-mix(in oklab, var(--status-accent) 6%, transparent);
  }

  .status-strip--accented .status-choice[aria-pressed='false']:hover {
    background: color-mix(in oklab, var(--status-accent) 17%, transparent);
  }

  .status-choice[aria-pressed='true']:focus-visible {
    outline-color: var(--ctp-mocha-crust);
  }

  .review-footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    background: var(--color-base-200);
  }

  .review-header .btn,
  .review-footer .btn {
    translate: none;
    box-shadow: none;
    text-shadow: none;
  }

  @media (max-width: 48rem) {
    .review-body {
      scroll-padding-top: 7rem;
    }

    .review-row {
      grid-template-columns: minmax(0, 1fr);
      gap: 0.35rem;
    }

    .review-header {
      --review-header-inset: 0.85rem;
    }

    .review-entry,
    .review-footer {
      padding-inline: 0.85rem;
    }

    .review-fallback {
      margin-inline: 0.4rem;
    }
  }

  @media (max-width: 25rem) {
    .status-choice {
      font-size: 0.625rem;
      overflow-wrap: anywhere;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .status-choice {
      transition: none;
    }
  }
</style>
