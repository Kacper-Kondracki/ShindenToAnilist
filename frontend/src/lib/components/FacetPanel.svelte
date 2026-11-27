<script lang="ts">
  import { onMount, untrack, type Snippet } from 'svelte';

  let {
    accent,
    children,
    class: className = ''
  }: { accent: string; children?: Snippet; class?: string } = $props();

  type Palette = { id: number; accent: string };
  type ClusterBox = readonly [
    left: number,
    top: number,
    width: number,
    height: number
  ];

  const panelId = $props.id();
  const particleMaskId = `${panelId}-particle-mask`;
  const layouts = ['wide', 'compact'] as const;
  let paletteId = 0;
  let palettes = $state<Palette[]>([
    { id: paletteId, accent: untrack(() => accent) }
  ]);
  let canAnimate = $state(false);

  onMount(() => {
    const motion = matchMedia('(prefers-reduced-motion: no-preference)');
    function updateMotion() {
      canAnimate = motion.matches;
    }

    updateMotion();
    motion.addEventListener('change', updateMotion);
    return () => motion.removeEventListener('change', updateMotion);
  });

  $effect(() => {
    const latestAccent = palettes.at(-1)?.accent;

    if (!canAnimate) {
      if (palettes.length !== 1 || latestAccent !== accent) {
        palettes = [{ id: ++paletteId, accent }];
      }
    } else if (latestAccent !== accent) {
      palettes = [...palettes, { id: ++paletteId, accent }];
    }
  });

  function finishRepaint(event: AnimationEvent, id: number) {
    if (event.target !== event.currentTarget) return;

    const index = palettes.findIndex((palette) => palette.id === id);
    if (index > 0) palettes = palettes.slice(index);
  }

  function syncParticleClock(layer: HTMLDivElement) {
    const previousLayer =
      layer.parentElement?.previousElementSibling?.querySelector(
        '.facet-particles'
      );
    const currentTime = previousLayer?.getAnimations({ subtree: true })[0]
      ?.currentTime;
    if (currentTime == null) return;

    for (const animation of layer.getAnimations({ subtree: true })) {
      animation.currentTime = currentTime;
    }
  }

  function clusterInsets([left, top, width, height]: ClusterBox) {
    return `${top}% ${100 - left - width}% ${100 - top - height}% ${left}%`;
  }

  function maskTransform([left, top, width, height]: ClusterBox) {
    return `translate(${left / 100} ${top / 100}) scale(${width / 10000} ${height / 10000})`;
  }

  const clusters = [
    {
      side: 'left',
      wide: [-6, 24, 80, 92],
      compact: [-22, 35, 103, 76],
      facets: [
        { tone: 'cool', points: '0 5%, 82% 68%, 13% 100%' },
        { tone: 'shadow', points: '0 5%, 29% 67%, 13% 100%' },
        { tone: 'glass', points: '0 42%, 29% 67%, 13% 100%' },
        { tone: 'warm', points: '29% 67%, 82% 68%, 13% 100%' },
        { tone: 'cool', points: '13% 100%, 82% 68%, 95% 97%' },
        { tone: 'edge', points: '0 5%, 82% 68%, 0 5.7%' },
        { tone: 'lit', points: '12% 26%, 27% 36%, 7% 34%' },
        { tone: 'glass', points: '81% 81%, 91% 86%, 76% 90%' }
      ]
    },
    {
      side: 'right',
      wide: [37, -14, 68, 88],
      compact: [21, -11, 101, 71],
      facets: [
        { tone: 'glass', points: '10% 0, 94% 22%, 70% 82%' },
        { tone: 'shadow', points: '10% 0, 46% 36%, 70% 82%' },
        { tone: 'warm', points: '46% 36%, 94% 22%, 70% 82%' },
        { tone: 'cool', points: '70% 82%, 94% 22%, 100% 75%' },
        { tone: 'lit', points: '44% 6%, 99% 0, 94% 22%' },
        { tone: 'edge', points: '10% 0, 71% 82%, 70% 82%' },
        { tone: 'lit', points: '48% 51%, 61% 68%, 47% 62%' },
        { tone: 'cool', points: '86% 80%, 100% 79%, 98% 94%' }
      ]
    }
  ] as const;

  const particles = [
    { x: 12, y: 19, size: 26, outlined: false },
    { x: 7, y: 39, size: 16, outlined: false },
    { x: 23, y: 33, size: 19, outlined: true },
    { x: 26, y: 48, size: 25, outlined: true },
    { x: 31, y: 12, size: 16, outlined: false },
    { x: 42, y: 23, size: 34, outlined: true },
    { x: 46, y: 12, size: 15, outlined: false },
    { x: 54, y: 14, size: 21, outlined: false },
    { x: 68, y: 32, size: 15, outlined: false },
    { x: 64, y: 25, size: 23, outlined: true },
    { x: 18, y: 55, size: 32, outlined: false },
    { x: 34, y: 63, size: 20, outlined: true },
    { x: 51, y: 76, size: 27, outlined: false },
    { x: 65, y: 64, size: 37, outlined: true },
    { x: 79, y: 73, size: 18, outlined: false },
    { x: 77, y: 47, size: 20, outlined: false },
    { x: 91, y: 62, size: 29, outlined: true },
    { x: 88, y: 78, size: 16, outlined: false },
    { x: 82, y: 89, size: 22, outlined: false }
  ];
</script>

<section
  class={`facet-panel ${className}`}
  style:--facet-accent={palettes[0]?.accent}
>
  <div class="facet-panel__art" aria-hidden="true">
    <svg class="facet-mask" width="0" height="0" focusable="false">
      <mask
        id={particleMaskId}
        x="0"
        y="0"
        width="1"
        height="1"
        maskUnits="objectBoundingBox"
        maskContentUnits="objectBoundingBox"
      >
        <rect width="1" height="1" fill="white" />
        {#each layouts as layout (layout)}
          <g class={`facet-mask--${layout}`} fill="black">
            {#each clusters as cluster (cluster.side)}
              <g transform={maskTransform(cluster[layout])}>
                {#each cluster.facets as { points } (points)}
                  <polygon points={points.replaceAll('%', '')} />
                {/each}
              </g>
            {/each}
          </g>
        {/each}
      </mask>
    </svg>
    {#each palettes as palette, index (palette.id)}
      <div
        class="facet-scene"
        class:facet-scene--repaint={index > 0}
        style:--facet-accent={palette.accent}
        onanimationend={(event) => finishRepaint(event, palette.id)}
      >
        <div
          class="facet-particles"
          style:mask-image={`url(#${particleMaskId})`}
          use:syncParticleClock
        >
          {#each particles as { x, y, size, outlined }, index}
            {@const duration = 38 + ((index * 7) % 15)}
            <div
              class="facet-particle"
              class:facet-particle--outlined={outlined}
              style:--particle-x={`${x}%`}
              style:--particle-y={`${y}%`}
              style:--particle-phase={x / 100}
              style:--particle-size={`${size / 16}rem`}
              style:--particle-duration={`${duration}s`}
              style:--particle-delay={`${(-duration * x) / 100}s`}
            ></div>
          {/each}
        </div>
        {#each clusters as { side, wide, compact, facets } (side)}
          <div
            class="facet-cluster"
            style:--cluster-wide={clusterInsets(wide)}
            style:--cluster-compact={clusterInsets(compact)}
          >
            {#each facets as { tone, points } (points)}
              <div
                class={`facet facet--${tone}`}
                style:clip-path={`polygon(${points})`}
              ></div>
            {/each}
          </div>
        {/each}
      </div>
    {/each}
  </div>
  {@render children?.()}
</section>

<style>
  .facet-scene {
    --facet-cool: color-mix(
      in oklab,
      var(--facet-accent) 67%,
      var(--ctp-mocha-blue)
    );
    --facet-warm: color-mix(
      in oklab,
      var(--facet-accent) 72%,
      var(--ctp-mocha-peach)
    );
    --facet-light: color-mix(
      in oklab,
      var(--facet-accent) 64%,
      var(--ctp-mocha-lavender)
    );
    position: absolute;
    inset: 0;
    background:
      radial-gradient(
        ellipse at 85% 8%,
        color-mix(in oklab, var(--facet-warm) 17%, transparent),
        transparent 53%
      ),
      radial-gradient(
        ellipse at 10% 100%,
        color-mix(in oklab, var(--facet-cool) 23%, transparent),
        transparent 58%
      ),
      linear-gradient(128deg, var(--color-base-100), var(--color-base-300) 76%);
  }

  .facet-panel {
    position: relative;
    isolation: isolate;
    overflow: hidden;
    border-color: color-mix(
      in oklab,
      var(--facet-accent) 24%,
      var(--color-base-200)
    );
  }

  .facet-panel__art {
    position: absolute;
    z-index: -1;
    inset: 0;
    container-type: size;
    overflow: hidden;
    pointer-events: none;
  }

  .facet-panel__art::after {
    position: absolute;
    inset: 0;
    background: radial-gradient(
      ellipse at 50% 49%,
      color-mix(in oklab, var(--color-base-300) 95%, transparent) 8%,
      color-mix(in oklab, var(--color-base-300) 72%, transparent) 28%,
      transparent 66%
    );
    content: '';
  }

  .facet-particles {
    --particle-color: color-mix(
      in oklab,
      var(--facet-accent) 28%,
      var(--color-base-content)
    );
    --particle-overscan: 3rem;
    --particle-travel: calc(100cqw + var(--particle-overscan) * 2);
    --particle-rise: calc(var(--particle-travel) * 0.24);
    --particle-angle: 76.5deg;

    position: absolute;
    inset: 0;
    mask-mode: luminance;
  }

  .facet-particle {
    --particle-turn: 360deg;

    position: absolute;
    top: var(--particle-y);
    left: var(--particle-x);
    inline-size: var(--particle-size);
    aspect-ratio: 2 / 1.73205;
    translate: -50% -50%;
    transform: rotate(var(--particle-angle));
    background: color-mix(in oklab, var(--particle-color) 21%, transparent);
    clip-path: polygon(50% 0, 100% 100%, 0 100%);
  }

  .facet-particle:nth-child(even) {
    --particle-turn: -360deg;
  }

  .facet-particle--outlined {
    background: color-mix(in oklab, var(--particle-color) 30%, transparent);
    clip-path: polygon(
      evenodd,
      50% 0,
      100% 100%,
      0 100%,
      50% 0,
      50% 12%,
      10.5% 91%,
      89.5% 91%,
      50% 12%
    );
  }

  .facet-cluster {
    position: absolute;
    inset: var(--cluster-wide);
  }

  .facet-mask {
    position: absolute;
  }

  .facet-mask--compact {
    display: none;
  }

  .facet {
    position: absolute;
    inset: 0;
  }

  .facet--glass {
    background: linear-gradient(
      124deg,
      color-mix(in oklab, var(--facet-accent) 43%, transparent),
      color-mix(in oklab, var(--facet-cool) 6%, transparent) 85%
    );
  }

  .facet--cool {
    background: linear-gradient(
      139deg,
      color-mix(in oklab, var(--facet-cool) 38%, transparent),
      color-mix(in oklab, var(--facet-accent) 11%, transparent) 82%
    );
  }

  .facet--warm {
    background: linear-gradient(
      205deg,
      color-mix(in oklab, var(--facet-warm) 46%, transparent),
      transparent 88%
    );
  }

  .facet--shadow {
    background: linear-gradient(
      152deg,
      color-mix(in oklab, var(--facet-cool) 12%, var(--color-base-300)),
      transparent 92%
    );
  }

  .facet--lit {
    background: linear-gradient(
      142deg,
      color-mix(in oklab, var(--facet-light) 52%, transparent),
      color-mix(in oklab, var(--facet-warm) 10%, transparent)
    );
  }

  .facet--edge {
    background: linear-gradient(
      135deg,
      transparent 4%,
      color-mix(in oklab, var(--facet-light) 58%, transparent) 29%,
      transparent 77%
    );
  }

  @media (width <= 48rem) {
    .facet-particle {
      inline-size: calc(var(--particle-size) * 0.76);
    }

    .facet-cluster {
      inset: var(--cluster-compact);
    }

    .facet-mask--wide {
      display: none;
    }

    .facet-mask--compact {
      display: initial;
    }
  }

  @media (prefers-reduced-motion: no-preference) {
    .facet-scene--repaint {
      animation: facet-repaint 850ms cubic-bezier(0.25, 0.65, 0.35, 1) both;
    }

    .facet-particle {
      top: calc(
        var(--particle-y) + var(--particle-rise) * var(--particle-phase)
      );
      left: calc(-1 * var(--particle-overscan));
      animation: facet-particle-flight var(--particle-duration) linear
        var(--particle-delay) infinite;
    }
  }

  @keyframes facet-repaint {
    from {
      clip-path: polygon(-100cqh 0, -82cqh 0, 0 82%, -18cqh 100%, -100cqh 100%);
    }

    to {
      clip-path: polygon(
        -100cqh 0,
        calc(100% + 38cqh) 0,
        calc(100% + 70cqh) 32%,
        calc(100% + 2cqh) 100%,
        -100cqh 100%
      );
    }
  }

  @keyframes facet-particle-flight {
    from {
      transform: translate3d(0, 0, 0) rotate(var(--particle-angle));
    }

    to {
      transform: translate3d(
          var(--particle-travel),
          calc(-1 * var(--particle-rise)),
          0
        )
        rotate(calc(var(--particle-angle) + var(--particle-turn)));
    }
  }
</style>
