<script lang="ts">
  import { ChevronDown, ChevronRight, Loader2, ExternalLink, AlertCircle } from '@lucide/svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import Button from '../../Button.svelte';
  import EndpointItem from './EndpointItem.svelte';
  import { onMount } from 'svelte';

  interface OpenAPISchema {
    paths: Record<string, Record<string, EndpointSpec>>;
    components?: {
      schemas?: Record<string, SchemaSpec>;
    };
  }

  interface EndpointSpec {
    summary?: string;
    description?: string;
    tags?: string[];
    parameters?: ParameterSpec[];
    requestBody?: {
      content?: {
        'application/json'?: {
          schema?: SchemaSpec;
        };
      };
    };
    responses?: Record<string, ResponseSpec>;
  }

  interface ParameterSpec {
    name: string;
    in: 'path' | 'query' | 'header';
    required?: boolean;
    description?: string;
    schema?: {
      type?: string;
      default?: unknown;
      enum?: string[];
    };
  }

  interface SchemaSpec {
    type?: string;
    properties?: Record<string, SchemaSpec>;
    required?: string[];
    items?: SchemaSpec;
    $ref?: string;
    allOf?: SchemaSpec[];
    anyOf?: SchemaSpec[];
    oneOf?: SchemaSpec[];
    default?: unknown;
    description?: string;
    enum?: string[];
    example?: unknown;
  }

  interface ResponseSpec {
    description?: string;
    content?: {
      'application/json'?: {
        schema?: SchemaSpec;
      };
    };
  }

  interface APIBrowserProps {
    apiKey?: string;
  }

  let { apiKey = '' }: APIBrowserProps = $props();

  let schema = $state.raw<OpenAPISchema | null>(null);

  let loading = $state(true);

  let error = $state.raw<string | null>(null);

  let expandedTags = $state.raw<Set<string>>(new Set());

  let searchQuery = $state('');

  onMount(() => {
    async function fetchSchema() {
      try {
        const res = await fetch('/openapi.json');
        if (!res.ok) throw new Error('Failed to fetch OpenAPI schema');
        const data = await res.json();
        schema = data;
      } catch (err) {
        error = err instanceof Error ? err.message : 'Unknown error';
      } finally {
        loading = false;
      }
    }
    fetchSchema();
  });

  const endpointsByTag = $derived.by(() => {
    const endpointsByTag: Record<
      string,
      Array<{ path: string; method: string; spec: EndpointSpec }>
    > = Object.create(null);
    if (schema)
      for (const [path, methods] of Object.entries(schema.paths)) {
        for (const [method, spec] of Object.entries(methods)) {
          if (method === 'parameters') continue; // Skip path-level parameters

          const tags = spec.tags || ['Other'];
          for (const tag of tags) {
            if (!endpointsByTag[tag]) {
              endpointsByTag[tag] = [];
            }
            endpointsByTag[tag].push({ path, method, spec });
          }
        }
      }
    return endpointsByTag;
  });

  // Filter endpoints based on search
  const filteredTags = $derived(
    Object.entries(endpointsByTag)
      .map(([tag, endpoints]) => {
        if (!searchQuery) return { tag, endpoints };

        const filtered = endpoints.filter(({ path, method, spec }) => {
          const searchLower = searchQuery.toLowerCase();
          return (
            path.toLowerCase().includes(searchLower) ||
            method.toLowerCase().includes(searchLower) ||
            (spec.summary?.toLowerCase() || '').includes(searchLower) ||
            (spec.description?.toLowerCase() || '').includes(searchLower)
          );
        });

        return { tag, endpoints: filtered };
      })
      .filter(({ endpoints }) => endpoints.length > 0)
      .sort((a, b) => a.tag.localeCompare(b.tag)),
  );

  const toggleTag = (tag: string) => {
    expandedTags = (() => {
      const next = new Set(expandedTags);
      if (next.has(tag)) {
        next.delete(tag);
      } else {
        next.add(tag);
      }
      return next;
    })();
  };

  const expandAll = () => {
    expandedTags = new Set(filteredTags.map((t) => t.tag));
  };

  const collapseAll = () => {
    expandedTags = new Set();
  };
</script>

{#if loading}
  <div class="flex justify-center py-12">
    <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
  </div>
{:else}
  {#if error || !schema}
    <Card>
      <CardContent className="py-8">
        <div class="text-center text-red-700 dark:text-red-400">
          <AlertCircle class="w-12 h-12 mx-auto mb-3 opacity-50" />
          <p>Failed to load API schema</p>
          <p class="text-sm text-bambu-gray mt-1">{error}</p>
        </div>
      </CardContent>
    </Card>
  {:else}
    <div class="space-y-4">
      <!-- Header -->
      <div class="flex items-center justify-between gap-4">
        <div class="flex-1">
          <input
            type="text"
            aria-label="Search endpoints"
            value={searchQuery}
            oninput={(e) => (searchQuery = e.currentTarget.value)}
            placeholder="Search endpoints..."
            class="w-full max-w-md px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
          />
        </div>
        <div class="flex items-center gap-2">
          <Button variant="secondary" size="sm" onclick={expandAll}>Expand All</Button>
          <Button variant="secondary" size="sm" onclick={collapseAll}>Collapse All</Button>
          <a
            href={'/docs'}
            target="_blank"
            rel="noopener noreferrer"
            class="flex items-center gap-1 text-sm text-bambu-green hover:underline"
          >
            <ExternalLink class="w-4 h-4" />
            Swagger UI
          </a>
        </div>
      </div>

      <!-- Endpoint count -->
      <p class="text-sm text-bambu-gray">
        {filteredTags.reduce((acc, t) => acc + t.endpoints.length, 0)} endpoints in {filteredTags.length} categories
      </p>

      <!-- Endpoints by Tag -->
      <div class="space-y-3">
        {#each filteredTags as { tag, endpoints } (tag)}
          <Card>
            <button
              onclick={() => toggleTag(tag)}
              class="w-full flex items-center justify-between p-4 hover:bg-bambu-dark-tertiary/30 transition-colors text-left"
            >
              <div class="flex items-center gap-2">
                {#if expandedTags.has(tag)}<ChevronDown class="w-5 h-5 text-bambu-gray" />{:else}<ChevronRight
                    class="w-5 h-5 text-bambu-gray"
                  />{/if}
                <h3 class="text-base font-semibold text-white capitalize">{tag.replace(/-/g, ' ')}</h3>
                <span class="text-xs bg-bambu-dark-tertiary px-2 py-0.5 rounded-full text-bambu-gray">
                  {endpoints.length}
                </span>
              </div>
            </button>

            {#if expandedTags.has(tag)}<CardContent className="pt-0 space-y-2">
                {#each endpoints as { path, method, spec } (`${method}-${path}`)}
                  <EndpointItem {path} {method} {spec} {schema} {apiKey} />
                {/each}
              </CardContent>{/if}
          </Card>
        {/each}
      </div>
    </div>
  {/if}
{/if}
