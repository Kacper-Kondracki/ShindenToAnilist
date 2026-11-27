export type ContextMenuItem = {
  id: string;
  label: string;
  icon?: string;
  checked?: boolean;
  disabled?: boolean;
  danger?: boolean;
  dividerBefore?: boolean;
  onSelect: () => void | Promise<void>;
};

type ContextMenuStatus = 'closed' | 'open' | 'closing';

type ContextMenuSnapshot = {
  status: ContextMenuStatus;
  items: ContextMenuItem[];
  ariaLabel: string;
  x: number;
  y: number;
  portalTarget: HTMLElement | null;
};

const closeAnimationMs = 120;

let closeTimer: ReturnType<typeof setTimeout> | undefined;
let menu = $state<ContextMenuSnapshot>({
  status: 'closed',
  items: [],
  ariaLabel: 'Menu kontekstowe',
  x: 0,
  y: 0,
  portalTarget: null
});

export const contextMenu = {
  get status() {
    return menu.status;
  },
  get isVisible() {
    return menu.status !== 'closed';
  },
  get items() {
    return menu.items;
  },
  get ariaLabel() {
    return menu.ariaLabel;
  },
  get x() {
    return menu.x;
  },
  get y() {
    return menu.y;
  },
  get portalTarget() {
    return menu.portalTarget;
  }
};

export function openContextMenu(input: {
  items: ContextMenuItem[];
  ariaLabel?: string;
  x: number;
  y: number;
  portalTarget?: HTMLElement | null;
}) {
  const enabledItems = input.items.filter((item) => !item.disabled);

  if (enabledItems.length === 0) {
    closeContextMenu();
    return;
  }

  clearCloseTimer();
  menu = {
    status: 'open',
    items: input.items,
    ariaLabel: input.ariaLabel ?? 'Menu kontekstowe',
    x: input.x,
    y: input.y,
    portalTarget: input.portalTarget ?? null
  };
}

export function closeContextMenu() {
  if (menu.status !== 'open') {
    return;
  }

  menu.status = 'closing';
  closeTimer = setTimeout(() => {
    menu = {
      ...menu,
      status: 'closed',
      items: [],
      portalTarget: null
    };
    closeTimer = undefined;
  }, closeAnimationMs);
}

function clearCloseTimer() {
  if (closeTimer === undefined) {
    return;
  }

  clearTimeout(closeTimer);
  closeTimer = undefined;
}
