<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import AboutView, { type LicensedPackage } from "uifussel/components/AboutView.svelte";
  import licenseText from "../../LICENSE?raw";
  import logo from "../../src-tauri/icons/icon.svg";
  import { REPO } from "../lib/updates";
  import packages from "../licenses.json";
</script>

<AboutView
  name="pkgfussel"
  {logo}
  description="A fusselige package manager."
  license="AGPL-3.0-or-later"
  {licenseText}
  links={[
    { label: "Source code", url: REPO },
    { label: "Releases", url: `${REPO}/releases` },
    { label: "Report a bug", url: `${REPO}/issues` },
  ]}
  packages={packages as LicensedPackage[]}
  onOpen={openUrl}
/>
