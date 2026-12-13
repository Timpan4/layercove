<script lang="ts">
  import { Layers3, Printer } from '@lucide/svelte';
  import { type SettingsScope, type SlicerSettingsSidebarProps, modes, humanizeEnumLabel } from './sidebar';
  import NumberSettingInput from './NumberSettingInput.svelte';
  import Preset from './Preset.svelte';
  let props: SlicerSettingsSidebarProps = $props();
  const page = $derived(props.pages.find((item) => item.id === props.pageId) ?? props.pages[0]);
  let search = $state('');
  const id = $props.id();
  let editingKey = $state<string | null>(null);
  let modifiedOnly = $state(false);
  const quickKeys = ['layer_height', 'sparse_infill_density', 'enable_support'];
  const query = $derived(search.trim().toLowerCase());
  const filtered = $derived(!props.quick && (query !== '' || modifiedOnly));
  const visible = $derived(
    props.settings.filter((setting) => {
      if (props.quick) return setting.scope === 'global' && quickKeys.includes(setting.key);
      if (setting.scope !== props.scope) return false;
      if (filtered)
        return (
          (!modifiedOnly || setting.modified || editingKey === setting.key) &&
          (setting.label + ' ' + setting.key).toLowerCase().includes(query)
        );
      return modes.indexOf(setting.mode) <= modes.indexOf(props.mode);
    }),
  );
  const groups = $derived(
    props.quick || filtered
      ? [{ label: '', options: visible.map((field) => field.key) }]
      : (page?.groups ?? []),
  );
  const scopes: SettingsScope[] = $derived(props.supportsObjectState ? ['global', 'object'] : ['global']);
  const selected = $derived(props.objects?.find((object) => object.id === props.selectedObjectId));
  const disabled = $derived(!props.quick && props.scope === 'object' && (!selected || selected.locked));
</script>

<aside class="flex min-w-0 flex-col gap-2 text-white">
  {#if props.selectionPanel}
    {@render props.selectionPanel()}
  {:else}
    <section
      class="min-w-0 shrink-0 rounded-md border border-white/10 bg-[#292a2e] p-3 shadow-md shadow-black/15"
    >
      <div class="mb-2 flex items-center gap-2 text-base font-semibold">
        <Printer class="h-4 w-4 text-bambu-green" />Printer
      </div>
      <Preset
        label="Machine preset"
        value={props.printerName ?? ''}
        options={props.printerOptions ?? []}
        onChange={(value) => props.onPrinterChange?.(value)}
      />
    </section>
    <section
      class="min-w-0 shrink-0 rounded-md border border-white/10 bg-[#292a2e] p-3 shadow-md shadow-black/15"
    >
      <div class="mb-2 flex items-center gap-2 text-base font-semibold">
        <span class="h-4 w-1.5 rounded-sm bg-bambu-green"></span>Filament
      </div>
      <Preset
        label="Filament preset"
        value={props.filamentName ?? ''}
        options={props.filamentOptions ?? []}
        onChange={(value) => props.onFilamentChange?.(value)}
      />
    </section>
  {/if}
  <section onfocusout={props.onSettingEditEnd} class="flex min-w-0 shrink-0 flex-col">
    {#if !props.quick}
      <div class="flex items-center justify-between border-b border-white/10 px-3 py-2">
        <div class="flex items-center gap-2 text-base font-semibold">
          <Layers3 class="h-4 w-4 text-bambu-green" />Process
        </div>
        <div class="flex rounded-md border border-white/10 bg-black/20 p-0.5">
          {#each modes as item (item)}
            <button
              type="button"
              onclick={() => props.onModeChange(item)}
              class={`min-h-10 rounded-sm px-2 text-xs capitalize ${props.mode === item ? 'bg-white/10 text-white' : 'text-bambu-gray'}`}
            >
              {item}
            </button>
          {/each}
        </div>
      </div>
      {#if !props.selectionPanel}
        <div class="border-b border-white/10 p-3">
          <Preset
            label="Process preset"
            value={props.processName ?? ''}
            options={props.processOptions ?? []}
            onChange={(value) => props.onProcessChange?.(value)}
          />
        </div>
      {/if}
      <div class="flex border-b border-white/10 px-2">
        {#each scopes as item (item)}
          <button
            type="button"
            onclick={() => props.onScopeChange(item)}
            class={`min-h-10 flex-1 text-xs capitalize ${props.scope === item ? 'border-b-2 border-bambu-green text-white' : 'text-bambu-gray'}`}
          >
            {item}
          </button>
        {/each}
      </div>
      {#if props.supportsObjectState && props.scope === 'object' && props.objects}
        <div class="p-2">
          {#each props.objects as object (object.id)}
            <div
              class={`mb-1 flex min-h-11 items-center gap-2 rounded-sm px-2 ${props.selectedObjectId === object.id ? 'bg-bambu-green/15' : ''}`}
            >
              <button
                type="button"
                onclick={() => props.onObjectSelect?.(object.id)}
                class="min-w-0 flex-1 truncate text-left text-xs text-bambu-gray-light"
              >
                {object.name}
              </button><button
                type="button"
                aria-label={`${object.hidden ? 'Show' : 'Hide'} ${object.name}`}
                onclick={() => props.onObjectVisibilityChange?.(object.id, !object.hidden)}
                class="text-xs text-bambu-gray"
              >
                {object.hidden ? 'Show' : 'Hide'}
              </button><button
                type="button"
                aria-label={`${object.locked ? 'Unlock' : 'Lock'} ${object.name}`}
                onclick={() => props.onObjectLockChange?.(object.id, !object.locked)}
                class="text-xs text-bambu-gray"
              >
                {object.locked ? 'Unlock' : 'Lock'}
              </button>
            </div>
          {/each}
        </div>
      {/if}
      <div class="my-2 flex gap-2">
        <input
          type="search"
          aria-label="Search all settings"
          placeholder="Search all settings"
          bind:value={search}
          class="min-w-0 flex-1 rounded-lg bg-white/5 px-3 text-sm"
        />
        <button
          type="button"
          class="min-h-10 rounded-lg border border-white/15 px-2 text-xs aria-pressed:text-emerald-300"
          aria-pressed={modifiedOnly}
          onclick={() => (modifiedOnly = !modifiedOnly)}
        >
          Modified
        </button>
      </div>
      {#if !filtered}
        <div class="flex shrink-0 flex-wrap border-b border-white/10">
          {#each props.pages as item (item.id)}
            <button
              type="button"
              onclick={() => props.onPageChange(item.id)}
              class={`min-h-11 shrink-0 border-b-2 px-3 text-xs ${page?.id === item.id ? 'border-bambu-green text-white' : 'border-transparent text-bambu-gray'}`}
            >
              {item.label}
            </button>
          {/each}
        </div>
      {/if}
    {/if}
    <fieldset {disabled} class="min-w-0">
      {#if !props.quick && !groups.some( (group) => visible.some( (field) => group.options.includes(field.key) ) )}
        <p class="py-4 text-sm text-bambu-gray-light">
          {filtered
            ? 'No matching settings.'
            : props.mode !== 'expert'
              ? 'Try Advanced or Expert to see more settings in this category.'
              : 'No settings available for this scope.'}
        </p>
      {/if}
      {#each groups as group}{@const fields = visible.filter((setting) =>
          group.options.includes(setting.key),
        )}
        {#if fields.length}
          <section>
            {#if group.label}<h3 class="border-b border-white/10 pb-1.5 text-[11px] font-semibold text-white">
                {group.label}
              </h3>{/if}
            {#each fields as field (field.key)}
              {@const unitId = field.unit ? `${id}-unit-${field.key}` : undefined}
              <div class="flex items-center gap-1">
                <label
                  onfocusin={() => editingKey = field.key}
                  onfocusout={() => editingKey = null}
                  title={field.description}
                  class="flex min-h-12 min-w-0 flex-1 items-center justify-between gap-3 border-b border-white/8 py-2 text-xs text-bambu-gray-light"
                >
                  <span class="min-w-0 flex-1 break-words">
                    {field.label}{#if field.unit}<small id={unitId} aria-hidden="true"> ({field.unit})</small>{/if}
                  </span>
                  {#if field.kind === 'boolean'}
                    <input
                      type="checkbox"
                      aria-describedby={unitId}
                      checked={field.value === 'true' || field.value === '1'}
                      onchange={(event) =>
                        props.onSettingChange(field.key, String(event.currentTarget.checked))}
                      class="h-5 w-5 accent-bambu-green"
                    />
                  {:else}
                    {#if field.kind === 'select'}<select
                        aria-describedby={unitId}
                        value={field.value}
                        onchange={(event) => props.onSettingChange(field.key, event.currentTarget.value)}
                        class="min-h-9 max-w-40 rounded-sm border border-white/10 bg-[#35363b] px-2 text-xs text-white outline-none focus:border-bambu-green"
                      >
                        {#each field.choices as choice (choice.value)}
                          <option value={choice.value}>{humanizeEnumLabel(choice.label)}</option>
                        {/each}
                      </select>
                    {:else}
                      {#if field.kind === 'number'}{#key props.scope === 'object' ? props.selectedObjectId : 'global'}
                          <NumberSettingInput
                            {field}
                            {unitId}
                            onChange={(value) => props.onSettingChange(field.key, value)}
                            className="min-h-9 w-24 rounded-sm border border-white/10 bg-[#35363b] px-2 text-right text-xs text-white outline-none focus:border-bambu-green"
                          />
                        {/key}
                      {:else}
                        <input
                          type="text"
                          aria-describedby={unitId}
                          value={field.value}
                          oninput={(event) => props.onSettingChange(field.key, event.currentTarget.value)}
                          class="min-h-9 w-24 rounded-sm border border-white/10 bg-[#35363b] px-2 text-right text-xs text-white outline-none focus:border-bambu-green"
                        />
                      {/if}
                    {/if}
                  {/if}
                </label>
                {#if field.modified && props.onReset}
                  <button
                    type="button"
                    class="h-10 w-9 text-emerald-300"
                    aria-label={'Reset ' + field.label}
                    onclick={() => props.onReset?.(field.key)}
                  >
                    ↺
                  </button>
                {/if}
              </div>
            {/each}
          </section>
        {/if}
      {/each}
    </fieldset>
    {@render props.children?.()}
  </section>
</aside>
