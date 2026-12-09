<!--
  Beállítások (SPEC §5.6, §3.3, ADR-009): one calm dialog with a left section list — no nested modals.
  Opens on `ui.settingsOpen`, on the section in `ui.settingsSection` (e.g. "+ Új könyv…" → Források).
-->
<script lang="ts">
  import Bug from "@lucide/svelte/icons/bug";
  import BookOpen from "@lucide/svelte/icons/book-open";
  import FileText from "@lucide/svelte/icons/file-text";
  import FolderTree from "@lucide/svelte/icons/folder-tree";
  import Info from "@lucide/svelte/icons/info";
  import Printer from "@lucide/svelte/icons/printer";
  import Send from "@lucide/svelte/icons/send";
  import Sparkles from "@lucide/svelte/icons/sparkles";
  import X from "@lucide/svelte/icons/x";
  import { Dialog } from "bits-ui";

  import Button from "../components/Button.svelte";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import AboutSection from "./AboutSection.svelte";
  import AiSection from "./AiSection.svelte";
  import DebugSection from "./DebugSection.svelte";
  import DocTypesSection from "./DocTypesSection.svelte";
  import PrintSection from "./PrintSection.svelte";
  import TelegramSection from "../capture/TelegramSection.svelte";
  import SourcesSection from "./SourcesSection.svelte";
  import TopicsSection from "./TopicsSection.svelte";

  const s = hu.settings;
  const sections = [
    { id: "ai", label: s.nav.ai, icon: Sparkles },
    { id: "telegram", label: s.nav.telegram, icon: Send },
    { id: "sources", label: s.nav.sources, icon: BookOpen },
    { id: "topics", label: s.nav.topics, icon: FolderTree },
    { id: "print", label: s.nav.print, icon: Printer },
    { id: "doctypes", label: s.nav.docTypes, icon: FileText },
    { id: "debug", label: s.nav.debug, icon: Bug },
    { id: "about", label: s.nav.about, icon: Info },
  ] as const;
</script>

<Dialog.Root bind:open={ui.settingsOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="fixed inset-0 z-40 bg-ink/35" />
    <Dialog.Content
      class="fixed top-1/2 left-1/2 z-50 flex h-[min(820px,calc(100vh-40px))] w-[min(1180px,calc(100vw-40px))] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-card border border-line-strong bg-paper shadow-paper"
    >
      <div class="flex h-14 shrink-0 items-center gap-3 border-b border-line px-5">
        <Dialog.Title class="text-xl font-bold text-ink">{s.heading}</Dialog.Title>
        <div class="ml-auto">
          <Button variant="ghost" icon={X} label={s.close} onclick={() => (ui.settingsOpen = false)} />
        </div>
      </div>

      <div class="grid min-h-0 flex-1 grid-cols-[15rem_minmax(0,1fr)]">
        <nav class="flex flex-col gap-1 border-r border-line bg-archive p-3" aria-label={s.nav.label}>
          {#each sections as sec (sec.id)}
            {@const on = ui.settingsSection === sec.id}
            {@const Icon = sec.icon}
            <button
              type="button"
              aria-current={on ? "page" : undefined}
              class="flex min-h-10 items-center gap-2.5 rounded-control px-3 py-1.5 text-left text-base transition-colors {on
                ? 'bg-primary-subtle font-semibold text-primary'
                : 'text-ink hover:bg-desk'}"
              onclick={() => (ui.settingsSection = sec.id)}
            >
              <Icon size={17} aria-hidden="true" />{sec.label}
            </button>
          {/each}
        </nav>

        <div class="min-h-0 overflow-y-auto">
          {#if ui.settingsSection === "ai"}
            <AiSection />
          {:else if ui.settingsSection === "telegram"}
            <TelegramSection />
          {:else if ui.settingsSection === "sources"}
            <SourcesSection />
          {:else if ui.settingsSection === "topics"}
            <TopicsSection />
          {:else if ui.settingsSection === "print"}
            <PrintSection />
          {:else if ui.settingsSection === "doctypes"}
            <DocTypesSection />
          {:else if ui.settingsSection === "debug"}
            <DebugSection />
          {:else}
            <AboutSection />
          {/if}
        </div>
      </div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
