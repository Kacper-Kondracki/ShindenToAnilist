<script lang="ts">
  import { reportFailure } from '../api/diagnostics';
  import { isTauriRuntime, openDesktopLink } from '../api/runtime';
  import WorkflowHelpDemo from './WorkflowHelpDemo.svelte';
  import EntryRow, { type EntryRowTone } from './workspace/EntryRow.svelte';
  import { animeListTabs } from './workspace/tabs';

  const reviewTab = animeListTabs[0].label;
  const importSites = [
    { name: 'AniList', url: 'https://anilist.co/settings/import' },
    { name: 'MyAnimeList', url: 'https://myanimelist.net/import.php' }
  ];
  const statuses: { tone: EntryRowTone; label: string; detail: string }[] = [
    {
      tone: 'matched',
      label: 'Automatyczne',
      detail: 'Aplikacja wybrała tytuł'
    },
    {
      tone: 'review',
      label: 'Niepewne',
      detail: 'Są propozycje do wyboru'
    },
    {
      tone: 'unmatched',
      label: 'Brak kandydatów',
      detail: 'Wyszukaj samodzielnie'
    },
    { tone: 'info', label: 'Ręczne', detail: 'Twój wybór' },
    {
      tone: 'suppressed',
      label: 'Zastąpione',
      detail: 'Inny wpis przejął dopasowanie'
    },
    { tone: 'ignored', label: 'Ignorowane', detail: 'Pominięte w eksporcie' }
  ];
  const shortcuts = [
    { keys: ['/', 'Ctrl+F'], action: 'Szukaj tytułu' },
    { keys: ['←', '→'], action: 'Przełącz między listą a wynikami' },
    { keys: ['↑', '↓'], action: 'Zmień wpis lub wynik' },
    { keys: ['Enter'], action: 'Wybierz wynik' },
    { keys: ['Ctrl+Enter'], action: 'Wybierz wynik i przejdź dalej' },
    { keys: ['1–5'], action: 'Ustaw status w oknie statusów' },
    { keys: ['0'], action: 'Użyj domyślnego statusu' }
  ];

  let dialog: HTMLDialogElement;
  let dialogPanel: HTMLDivElement;
  let isDemoMounted = $state(false);
  let openRevision = 0;

  export function openHelp() {
    dialog.showModal();
    openRevision += 1;
    isDemoMounted = true;
  }

  async function finishClose() {
    const closingDialog = dialog;
    if (closingDialog.open) return;

    const revision = openRevision;
    const transitions = [
      ...closingDialog.getAnimations(),
      ...dialogPanel.getAnimations()
    ];
    await Promise.allSettled(
      transitions.map((transition) => transition.finished)
    );

    if (!closingDialog.open && revision === openRevision) {
      isDemoMounted = false;
    }
  }

  function openImportPage(event: MouseEvent, url: string) {
    if (
      globalThis.shindenToAnilist?.openExternalUrl === undefined &&
      !isTauriRuntime()
    ) {
      return;
    }

    event.preventDefault();
    void openDesktopLink(url).catch((error) => {
      reportFailure('open_xml_import_page', error);
    });
  }
</script>

<dialog
  class="modal"
  aria-labelledby="workflow-help-title"
  bind:this={dialog}
  onclose={finishClose}
>
  <div
    bind:this={dialogPanel}
    class="modal-box border-base-content/10 max-h-[calc(100dvh-1.5rem)] max-w-2xl border p-4 sm:px-6"
  >
    <div class="mb-2 flex items-center justify-between gap-3">
      <h2 id="workflow-help-title" class="text-xl font-bold">
        Jak przenieść listę?
      </h2>
      <button
        type="button"
        class="btn btn-ghost btn-square btn-sm text-muted"
        aria-label="Zamknij pomoc"
        onclick={() => dialog.close()}
      >
        <span class="icon-[lucide--x] size-5" aria-hidden="true"></span>
      </button>
    </div>

    <section aria-labelledby="workflow-review-title">
      <h3 id="workflow-review-title" class="text-sm font-bold">
        Zacznij od zakładki „{reviewTab}”
      </h3>
      {#if isDemoMounted}
        <WorkflowHelpDemo />
      {/if}

      <ul
        class="mt-2 grid gap-x-3 gap-y-1 px-2 text-xs sm:grid-cols-2"
        aria-label="Oznaczenia kandydatów"
      >
        <li class="flex items-center gap-2">
          <span
            class="icon-[lucide--star] text-warning mx-0.5 size-5 shrink-0"
            aria-hidden="true"
          ></span>
          <p class="text-muted">
            <strong class="text-base-content">Najlepszy kandydat</strong> bez automatycznego
            wyboru.
          </p>
        </li>
        <li class="flex items-center gap-2">
          <span
            class="border-warning/55 bg-warning/20 h-4 w-6 shrink-0 rounded-sm border"
            aria-hidden="true"
          ></span>
          <p class="text-muted">
            <strong class="text-warning">Żółte tło</strong> oznacza, że kandydat jest
            już dopasowany do innego wpisu.
          </p>
        </li>
      </ul>
    </section>

    <section class="mt-3" aria-labelledby="workflow-indicators-title">
      <h3 id="workflow-indicators-title" class="mb-1 text-sm font-bold">
        Kolory wpisów
      </h3>
      <ul class="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
        {#each statuses as status (status.tone)}
          <li class="bg-base-200 rounded-box min-w-0">
            <div class="status-example" inert aria-hidden="true">
              <EntryRow
                tone={status.tone}
                isSelected={false}
                ariaLabel={status.label}
                title={status.label}
                compact
                separated={false}
                onSelect={() => {}}
              >
                <p class="flex items-center gap-1 text-xs font-bold">
                  {#if status.tone === 'ignored'}
                    <span class="icon-[lucide--eye-off] size-3 shrink-0"></span>
                  {/if}
                  {status.label}
                </p>
                <p class="mt-0.5 text-xs opacity-80">{status.detail}</p>
              </EntryRow>
            </div>
            <span class="sr-only">{status.label}. {status.detail}.</span>
          </li>
        {/each}
      </ul>
    </section>

    <section class="mt-3" aria-labelledby="workflow-keyboard-title">
      <h3 id="workflow-keyboard-title" class="mb-1 text-sm font-bold">
        Skróty klawiszowe
      </h3>
      <dl
        class="grid grid-cols-[max-content_minmax(0,1fr)] gap-x-3 gap-y-0.5 text-xs min-[32rem]:grid-cols-[repeat(2,max-content_minmax(0,1fr))]"
      >
        {#each shortcuts as { keys, action } (action)}
          <div class="col-span-2 grid grid-cols-subgrid items-center">
            <dt class="flex items-center gap-1">
              {#each keys as key (key)}
                <kbd class="kbd kbd-xs">{key}</kbd>
              {/each}
            </dt>
            <dd class="text-muted">{action}</dd>
          </div>
        {/each}
      </dl>
    </section>

    <div
      class="border-base-content/10 mt-3 grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-3 gap-y-2 border-t pt-3 text-sm sm:grid-cols-[auto_minmax(0,1fr)_auto]"
    >
      <div
        class="border-base-content/10 bg-base-200 -ml-4 flex justify-end rounded-r-lg border-y border-r py-2 pr-2 pl-4 max-sm:row-span-2 sm:-ml-6 sm:pr-4 sm:pl-6"
      >
        <span class="btn btn-error btn-sm pointer-events-none">Eksport</span>
      </div>
      <div class="grid gap-1">
        <p class="font-semibold">Wgraj zapisany plik XML na stronie importu.</p>
        <p class="text-muted text-xs">
          Wpisy bez dopasowania zostaną pominięte.
        </p>
      </div>
      <div class="flex flex-wrap gap-2">
        {#each importSites as site (site.url)}
          <a
            class="btn btn-outline btn-sm"
            href={site.url}
            target="_blank"
            rel="noopener noreferrer"
            onclick={(event) => openImportPage(event, site.url)}
            onauxclick={(event) => {
              if (event.button === 1) openImportPage(event, site.url);
            }}
          >
            {site.name}
            <span
              class="icon-[lucide--external-link] size-3.5"
              aria-hidden="true"
            ></span>
          </a>
        {/each}
      </div>
    </div>
  </div>
  <form method="dialog" class="modal-backdrop" aria-hidden="true">
    <button type="submit" tabindex="-1">Zamknij pomoc</button>
  </form>
</dialog>

<style>
  .status-example :global(.entry-row) {
    min-height: 0;
    padding-block: var(--spacing);
  }
</style>
