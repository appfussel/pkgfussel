<script lang="ts">
  import { defaultSizes, type IconType } from "../lib/icons";

  /** A Lucide icon at UI size: 16px unless the icon has its own default; stroke 2 on 24 gives 1.3px lines. */
  let { of: Of, size, filled = false }: { of: IconType; size?: number; filled?: boolean } = $props();
</script>

<Of size={size ?? defaultSizes.get(Of) ?? 16} strokeWidth={2} fill={filled ? "currentColor" : "none"} aria-hidden="true" />
