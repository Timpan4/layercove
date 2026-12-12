<script lang="ts">
  import { untrack } from 'svelte';
  import { ChevronDown, ChevronRight, Play, Copy, Loader2, AlertCircle, CheckCircle } from '@lucide/svelte';
  import Button from '../../Button.svelte';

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

  interface APIResponse {
    status: number;
    statusText: string;
    headers: Record<string, string>;
    body: unknown;
    duration: number;
  }

  const METHOD_COLORS: Record<string, string> = {
    get: 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400 border-blue-300 dark:border-blue-500/30',
    post: 'bg-green-100 dark:bg-green-500/20 text-green-700 dark:text-green-400 border-green-300 dark:border-green-500/30',
    put: 'bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400 border-yellow-300 dark:border-yellow-500/30',
    patch:
      'bg-orange-100 dark:bg-orange-500/20 text-orange-700 dark:text-orange-400 border-orange-300 dark:border-orange-500/30',
    delete:
      'bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400 border-red-300 dark:border-red-500/30',
  };

  function resolveRef(schema: OpenAPISchema, ref: string): SchemaSpec {
    // Parse $ref like "#/components/schemas/PrinterCreate"
    if (typeof ref !== 'string' || !ref.startsWith('#/')) return {};
    let current: unknown = schema;
    for (const part of ref.slice(2).split('/')) {
      if (!current || typeof current !== 'object' || !Object.hasOwn(current, part)) return {};
      current = (current as Record<string, unknown>)[part];
    }
    return current && typeof current === 'object' ? current as SchemaSpec : {};
  }

  function getSchemaExample(schema: OpenAPISchema, spec: SchemaSpec, depth = 0): unknown {
    if (depth > 5) return '...';

    if (spec.$ref) {
      return getSchemaExample(schema, resolveRef(schema, spec.$ref), depth + 1);
    }

    if (spec.allOf) {
      const merged: Record<string, unknown> = {};
      for (const sub of spec.allOf) {
        const subExample = getSchemaExample(schema, sub, depth + 1);
        if (typeof subExample === 'object' && subExample !== null) {
          Object.assign(merged, subExample);
        }
      }
      return merged;
    }

    if (spec.example !== undefined) return spec.example;
    if (spec.default !== undefined) return spec.default;

    switch (spec.type) {
      case 'string':
        if (spec.enum) return spec.enum[0];
        return 'string';
      case 'integer':
      case 'number':
        return 0;
      case 'boolean':
        return false;
      case 'array':
        return spec.items ? [getSchemaExample(schema, spec.items, depth + 1)] : [];
      case 'object':
        if (spec.properties) {
          const obj: Record<string, unknown> = {};
          for (const [key, propSpec] of Object.entries(spec.properties)) {
            obj[key] = getSchemaExample(schema, propSpec, depth + 1);
          }
          return obj;
        }
        return {};
      default:
        return null;
    }
  }

  interface EndpointItemProps {
    path: string;
    method: string;
    spec: EndpointSpec;
    schema: OpenAPISchema;
    apiKey: string;
  }

  let { path, method, spec, schema, apiKey }: EndpointItemProps = $props();

  const parameterId = $props.id();

  let expanded = $state(false);

  const paramKey = (param: ParameterSpec) => `${param.in}:${param.name}`;
  let params = $state.raw<Record<string, string>>({});

  let bodyText = $state('');

  let response = $state.raw<APIResponse | null>(null);

  let loading = $state(false);

  let copied = $state(false);

  // Initialize params with defaults
  $effect(() => {
    if (expanded && spec.parameters) {
      const defaults: Record<string, string> = {};
      for (const param of spec.parameters) {
        if (param.schema?.default !== undefined) {
          defaults[paramKey(param)] = String(param.schema.default);
        }
      }
      params = { ...defaults, ...untrack(() => params) };
    }
  });

  // Initialize body with example
  $effect(() => {
    if (expanded && spec.requestBody?.content?.['application/json']?.schema && !bodyText) {
      const bodySchema = spec.requestBody.content['application/json'].schema;
      const example = getSchemaExample(schema, bodySchema);
      bodyText = JSON.stringify(example, null, 2);
    }
  });

  // Check for missing required parameters
  const getMissingParams = () => {
    const missing: string[] = [];
    for (const param of spec.parameters || []) {
      if (param.in === 'path' || param.required) {
        const value = params[paramKey(param)];
        if (value === undefined || value === '') {
          missing.push(param.name);
        }
      }
    }
    return missing;
  };

  const missingParams = $derived(getMissingParams());

  const executeRequest = async () => {
    if (missingParams.length > 0) {
      response = {
        status: 0,
        statusText: 'Validation Error',
        headers: {},
        body: `Missing required parameters: ${missingParams.join(', ')}`,
        duration: 0,
      };
      return;
    }

    loading = true;
    response = null;

    try {
      // Build URL with path and query params
      let url = path;
      const queryParams = new URLSearchParams();
      const requestHeaders = new Headers({ 'Content-Type': 'application/json' });

      for (const param of spec.parameters || []) {
        const value = params[paramKey(param)];
        if (value !== undefined && value !== '') {
          if (param.in === 'path') {
            url = url.replace(`{${param.name}}`, encodeURIComponent(value));
          } else if (param.in === 'query') {
            queryParams.append(param.name, value);
          } else if (param.in === 'header') {
            requestHeaders.set(param.name, value);
          }
        }
      }

      const queryString = queryParams.toString();
      // OpenAPI paths already include /api/v1 prefix
      const fullUrl = `${url}${queryString ? `?${queryString}` : ''}`;

      const destination = new URL(fullUrl, window.location.origin);
      if (destination.origin !== window.location.origin) throw new Error('Expected a same-origin API path.');
      if (apiKey) requestHeaders.set('X-API-Key', apiKey);

      const options: RequestInit = {
        method: method.toUpperCase(),
        headers: requestHeaders,
        redirect: 'error',
      };

      if (['post', 'put', 'patch'].includes(method) && bodyText) {
        options.body = bodyText;
      }

      const startTime = performance.now();
      const res = await fetch(destination.href, options);
      const duration = Math.round(performance.now() - startTime);

      const responseHeaders: Record<string, string> = {};
      res.headers.forEach((value, key) => {
        responseHeaders[key] = value;
      });

      let body: unknown;
      const contentType = res.headers.get('content-type');
      if (contentType?.includes('application/json')) {
        body = await res.json();
      } else {
        body = await res.text();
      }

      response = {
        status: res.status,
        statusText: res.statusText,
        headers: responseHeaders,
        body,
        duration,
      };
    } catch (err) {
      response = {
        status: 0,
        statusText: 'Network Error',
        headers: {},
        body: err instanceof Error ? err.message : 'Unknown error',
        duration: 0,
      };
    } finally {
      loading = false;
    }
  };

  const copyResponse = async () => {
    if (response) {
      const text = typeof response.body === 'string' ? response.body : JSON.stringify(response.body, null, 2);
      try {
        await navigator.clipboard.writeText(text);
        copied = true;
        setTimeout(() => (copied = false), 2000);
      } catch {
        // Fallback for non-HTTPS
        const textArea = document.createElement('textarea');
        textArea.value = text;
        textArea.style.position = 'fixed';
        textArea.style.left = '-999999px';
        document.body.appendChild(textArea);
        textArea.select();
        document.execCommand('copy');
        document.body.removeChild(textArea);
        copied = true;
        setTimeout(() => (copied = false), 2000);
      }
    }
  };

  const pathParams = $derived((spec.parameters || []).filter((p) => p.in === 'path'));

  const queryParamsSpec = $derived((spec.parameters || []).filter((p) => p.in === 'query' || p.in === 'header'));

  const hasBody = $derived(['post', 'put', 'patch'].includes(method) && spec.requestBody);
</script>

<div class="border border-bambu-dark-tertiary rounded-lg overflow-hidden">
  <button
    onclick={() => (expanded = !expanded)}
    class="w-full flex items-center gap-3 p-3 hover:bg-bambu-dark-tertiary/50 transition-colors text-left"
  >
    {#if expanded}<ChevronDown class="w-4 h-4 text-bambu-gray flex-shrink-0" />{:else}<ChevronRight
        class="w-4 h-4 text-bambu-gray flex-shrink-0"
      />{/if}
    <span
      class={`px-2 py-0.5 text-xs font-mono font-semibold uppercase rounded border ${METHOD_COLORS[method] || 'bg-gray-500/20 text-gray-400'}`}
    >
      {method}
    </span>
    <code class="text-sm text-white font-mono flex-1 truncate">{path}</code>
    {#if spec.summary}<span class="text-sm text-bambu-gray truncate max-w-[40%]">{spec.summary}</span>{/if}
  </button>

  {#if expanded}<div class="border-t border-bambu-dark-tertiary p-4 space-y-4 bg-bambu-dark/50">
      {#if spec.description}<p class="text-sm text-bambu-gray">{spec.description}</p>{/if}

      <!-- Path Parameters -->
      {#if pathParams.length > 0}<div class="space-y-2">
          <h4 class="text-sm font-medium text-white">Path Parameters</h4>
          <div class="space-y-2">
            {#each pathParams as param (param.name)}
              <div class="flex items-center gap-2">
                <label
                  for={`${parameterId}-path-${param.name}`}
                  class="text-sm text-bambu-gray w-32 flex-shrink-0"
                >
                  {param.name}{#if param.required}<span class="text-red-700 dark:text-red-400 ml-1">
                      *
                    </span>{/if}
                </label>
                <input
                  id={`${parameterId}-path-${param.name}`}
                  type="text"
                  value={params[paramKey(param)] || ''}
                  oninput={(e) => (params = { ...params, [paramKey(param)]: e.currentTarget.value })}
                  placeholder={param.description || param.schema?.type || 'value'}
                  class="flex-1 px-2 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm font-mono focus:border-bambu-green focus:outline-none"
                />
              </div>
            {/each}
          </div>
        </div>{/if}

      <!-- Query Parameters -->
      {#if queryParamsSpec.length > 0}<div class="space-y-2">
          <h4 class="text-sm font-medium text-white">Query and Header Parameters</h4>
          <div class="space-y-2">
            {#each queryParamsSpec as param (paramKey(param))}
              <div class="flex items-center gap-2">
                <label
                  for={`${parameterId}-${param.in}-${param.name}`}
                  class="text-sm text-bambu-gray w-32 flex-shrink-0"
                >
                  {param.name}{#if param.in === 'header'} (header){/if}{#if param.required}<span class="text-red-700 dark:text-red-400 ml-1">
                      *
                    </span>{/if}
                </label>
                {#if param.schema?.enum}<select
                    id={`${parameterId}-${param.in}-${param.name}`}
                    value={params[paramKey(param)] || ''}
                    onchange={(e) => (params = { ...params, [paramKey(param)]: e.currentTarget.value })}
                    class="flex-1 px-2 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                  >
                    <option value="">-- Select --</option>
                    {#each param.schema.enum as opt (opt)}
                      <option value={opt}>{opt}</option>
                    {/each}
                  </select>{:else}<input
                    id={`${parameterId}-${param.in}-${param.name}`}
                    type="text"
                    value={params[paramKey(param)] || ''}
                    oninput={(e) => (params = { ...params, [paramKey(param)]: e.currentTarget.value })}
                    placeholder={param.description || param.schema?.type || 'value'}
                    class="flex-1 px-2 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm font-mono focus:border-bambu-green focus:outline-none"
                  />{/if}
              </div>
            {/each}
          </div>
        </div>{/if}

      <!-- Request Body -->
      {#if hasBody}<div class="space-y-2">
          <h4 class="text-sm font-medium text-white">Request Body</h4>
          <textarea
            value={bodyText}
            oninput={(e) => (bodyText = e.currentTarget.value)}
            rows={8}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm font-mono focus:border-bambu-green focus:outline-none resize-y"
            placeholder="JSON request body..."></textarea>
        </div>{/if}

      <!-- Execute Button -->
      <div class="flex items-center gap-2">
        <Button onclick={executeRequest} disabled={loading}>
          {#if loading}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Play class="w-4 h-4" />{/if}
          Execute
        </Button>
        {#if missingParams.length > 0}<span
            class="text-xs text-yellow-700 dark:text-yellow-400 flex items-center gap-1"
          >
            <AlertCircle class="w-3 h-3" />
            Fill in: {missingParams.join(', ')}
          </span>{/if}
      </div>

      <!-- Response -->
      {#if response}<div class="space-y-2">
          <div class="flex items-center justify-between">
            <h4 class="text-sm font-medium text-white flex items-center gap-2">
              Response
              <span
                class={`px-2 py-0.5 text-xs rounded ${
                  response.status >= 200 && response.status < 300
                    ? 'bg-green-100 dark:bg-green-500/20 text-green-700 dark:text-green-400'
                    : response.status >= 400
                      ? 'bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400'
                      : 'bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400'
                }`}
              >
                {response.status}
                {response.statusText}
              </span>
              <span class="text-xs text-bambu-gray">{response.duration}ms</span>
            </h4>
            <Button variant="secondary" size="sm" onclick={copyResponse}>
              {#if copied}<CheckCircle class="w-3 h-3 text-green-600 dark:text-green-400" />{:else}<Copy
                  class="w-3 h-3"
                />{/if}
            </Button>
          </div>
          <pre
            class="p-3 bg-bambu-dark rounded-lg text-sm font-mono text-white overflow-auto max-h-96 border border-bambu-dark-tertiary">
                {typeof response.body === 'string' ? response.body : JSON.stringify(response.body, null, 2)}
              </pre>
        </div>{/if}
    </div>{/if}
</div>
