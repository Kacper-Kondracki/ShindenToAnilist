<script lang="ts">
  import { reportFailure } from '../../api/diagnostics';
  import { tick } from 'svelte';
  import {
    closeContextMenu,
    contextMenu,
    type ContextMenuItem
  } from './contextMenuState.svelte';

  let { onActionError }: { onActionError: (message: string) => void } =
    $props();

  let menuElement = $state<HTMLUListElement | null>(null);

  function portal(node: HTMLElement, target: HTMLElement | null) {
    function moveTo(parent: HTMLElement | null) {
      const destination = parent ?? document.body;
      if (node.parentNode !== destination) {
        destination.appendChild(node);
      }
    }

    moveTo(target);

    return {
      update: moveTo,
      destroy() {
        node.remove();
      }
    };
  }

  $effect(() => {
    const element = menuElement;
    if (contextMenu.status !== 'open' || element === null) {
      return;
    }

    const x = contextMenu.x;
    const y = contextMenu.y;
    const items = contextMenu.items;

    void tick().then(() => {
      if (
        contextMenu.status === 'open' &&
        contextMenu.items === items &&
        menuElement === element
      ) {
        positionMenu(element, x, y);
        element.focus({ preventScroll: true });
      }
    });
  });

  function positionMenu(element: HTMLUListElement, x: number, y: number) {
    const viewportPadding = 8;
    const left = Math.max(
      viewportPadding,
      Math.min(x, window.innerWidth - element.offsetWidth - viewportPadding)
    );
    const top = Math.max(
      viewportPadding,
      Math.min(y, window.innerHeight - element.offsetHeight - viewportPadding)
    );
    element.style.left = `${left}px`;
    element.style.top = `${top}px`;
  }

  async function selectItem(item: ContextMenuItem) {
    closeContextMenu();
    try {
      await item.onSelect();
    } catch (error) {
      reportFailure('workspace_menu_action', error);
      onActionError(`Nie udało się wykonać działania „${item.label}”.`);
    }
  }

  function handleItemClick(event: MouseEvent, item: ContextMenuItem) {
    event.stopPropagation();
    if (!item.disabled && contextMenu.status === 'open') {
      void selectItem(item);
    }
  }

  function handleMenuContextMenu(event: MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
  }

  function handleMenuKeydown(event: KeyboardEvent) {
    event.stopPropagation();

    if (event.key === 'Escape') {
      event.preventDefault();
      closeContextMenu();
    }
  }

  function handleWindowClick() {
    closeContextMenu();
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape' && contextMenu.isVisible) {
      event.preventDefault();
      closeContextMenu();
    }
  }
</script>

<svelte:window
  onclick={handleWindowClick}
  onkeydown={handleWindowKeydown}
  onresize={closeContextMenu}
/>

{#if contextMenu.isVisible}
  <ul
    bind:this={menuElement}
    use:portal={contextMenu.portalTarget}
    class:context-menu--closing={contextMenu.status === 'closing'}
    class="context-menu menu bg-base-100 rounded-box border-base-content/10 z-50 min-w-56 border p-1 shadow-xl"
    role="menu"
    tabindex="-1"
    aria-label={contextMenu.ariaLabel}
    onclick={(event) => event.stopPropagation()}
    oncontextmenu={handleMenuContextMenu}
    onkeydown={handleMenuKeydown}
  >
    {#each contextMenu.items as item (item.id)}
      {#if item.dividerBefore}
        <li class="context-menu__divider" aria-hidden="true"></li>
      {/if}
      <li role="none">
        <button
          type="button"
          role={item.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
          aria-checked={item.checked}
          aria-disabled={item.disabled}
          class:context-menu__item--danger={item.danger}
          disabled={item.disabled}
          onclick={(event) => handleItemClick(event, item)}
        >
          <span
            aria-hidden="true"
            class={`size-4 shrink-0 ${item.checked ? 'icon-[lucide--check]' : (item.icon ?? '')}`}
          ></span>
          <span class="truncate">{item.label}</span>
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .context-menu {
    position: fixed;
    overflow: hidden;
    outline: none;
    opacity: 1;
    transition: opacity 120ms ease;
  }

  @starting-style {
    .context-menu {
      opacity: 0;
    }
  }

  .context-menu--closing {
    pointer-events: none;
    opacity: 0;
  }

  .context-menu button {
    display: grid;
    width: 100%;
    grid-template-columns: 1rem minmax(0, 1fr);
    align-items: center;
    gap: calc(var(--spacing) * 2);
    text-align: left;
  }

  .context-menu button:active {
    background-color: transparent;
    color: inherit;
  }

  .context-menu button:disabled {
    pointer-events: none;
    cursor: not-allowed;
    opacity: 0.42;
  }

  .context-menu__item--danger {
    color: var(--color-error);
  }

  .context-menu__divider {
    height: var(--border);
    margin-block: calc(var(--spacing) * 1);
    background-color: color-mix(
      in oklab,
      var(--color-base-content) 10%,
      transparent
    );
  }

  @media (prefers-reduced-motion: reduce) {
    .context-menu {
      transition: none;
    }
  }
</style>
