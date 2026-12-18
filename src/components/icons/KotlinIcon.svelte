<!-- Kotlin's square with the notch, drawn like a Lucide icon. -->
<script module lang="ts">
  import { Icon, type LucideIconData, type LucideProps } from "@lucide/svelte";

  export const iconData = {
    name: "kotlin",
    size: 24,
    node: [["path", { d: "M4 4h16l-8 8 8 8H4z" }]],
  } satisfies LucideIconData;
</script>

<script lang="ts">
  let props: LucideProps = $props();
</script>

<Icon {...props} icon={iconData} />
