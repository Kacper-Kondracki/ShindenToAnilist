<script lang="ts">
  import type { Snippet } from 'svelte';

  type DialogTone = 'error' | 'warning';

  let {
    open,
    titleId,
    title,
    tone = 'warning',
    confirmTone = tone,
    cancelLabel = 'Anuluj',
    confirmLabel,
    onCancel,
    onConfirm,
    children
  }: {
    open: boolean;
    titleId: string;
    title: string;
    tone?: DialogTone;
    confirmTone?: DialogTone;
    cancelLabel?: string;
    confirmLabel: string;
    onCancel: () => void;
    onConfirm: () => void;
    children?: Snippet;
  } = $props();

  let dialog = $state<HTMLDialogElement>();

  $effect(() => {
    if (open && !dialog?.open) {
      dialog?.showModal();
    } else if (!open && dialog?.open) {
      dialog.close();
    }
  });

  function cancel(event: Event) {
    event.preventDefault();
    onCancel();
  }
</script>

<dialog
  class="modal"
  bind:this={dialog}
  aria-labelledby={titleId}
  oncancel={cancel}
>
  <div class="modal-box max-w-md">
    <div class="flex items-start gap-3">
      <span
        aria-hidden="true"
        class:text-error={tone === 'error'}
        class:text-warning={tone === 'warning'}
        class="icon-[lucide--triangle-alert] mt-1 size-5 shrink-0"
      ></span>
      <div class="min-w-0">
        <h2 id={titleId} class="text-lg font-bold">{title}</h2>
        {#if children}
          <div class="text-muted mt-2 text-sm leading-6">
            {@render children()}
          </div>
        {/if}
      </div>
    </div>
    <div class="modal-action">
      <button class="btn btn-ghost" type="button" onclick={onCancel}>
        {cancelLabel}
      </button>
      <button
        class:btn-error={confirmTone === 'error'}
        class:btn-warning={confirmTone === 'warning'}
        class="btn"
        type="button"
        onclick={onConfirm}
      >
        {confirmLabel}
      </button>
    </div>
  </div>
  <form
    method="dialog"
    class="modal-backdrop"
    aria-hidden="true"
    onsubmit={cancel}
  >
    <button type="submit" tabindex="-1">{cancelLabel}</button>
  </form>
</dialog>
