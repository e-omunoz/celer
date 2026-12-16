let seq = 0;

/**
 * Celer mark: the Ember "C" with data rows leaving through its opening. Bars use the text colour. The "C" reads
 * --brand-1..3, which only the Gentleman Sexy theme sets (App.css); every other theme keeps the Ember colours.
 */
export function Mark(props: { size?: number; class?: string }) {
  const size = () => props.size ?? 22;
  const id = `celer-ember-${++seq}`;
  return (
    <svg class={props.class} width={size()} height={size()} viewBox="150 220 780 584" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id={id} x1="230" y1="250" x2="660" y2="780" gradientUnits="userSpaceOnUse">
          <stop style={{ "stop-color": "var(--brand-1, #FFA15C)" }} />
          <stop offset=".55" style={{ "stop-color": "var(--brand-2, #F26B2A)" }} />
          <stop offset="1" style={{ "stop-color": "var(--brand-3, #D9481C)" }} />
        </linearGradient>
      </defs>
      <path d="M625.8 344.7A250 250 0 1 0 625.8 679.3" stroke={`url(#${id})`} stroke-width="118" stroke-linecap="round" />
      <rect x="470" y="406" width="320" height="56" rx="28" fill="currentColor" />
      <rect x="410" y="484" width="490" height="56" rx="28" fill="currentColor" />
      <rect x="470" y="562" width="320" height="56" rx="28" fill="currentColor" />
    </svg>
  );
}
