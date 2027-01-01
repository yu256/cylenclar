export class ApiError extends Error {
  readonly status: number;

  readonly issues: { path: string; code: string }[];
  constructor(message: string, status: number, issues: { path: string; code: string }[] = []) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.issues = issues;
  }
}

const API_BASE_URL = import.meta.env.VITE_API_BASE_URL ?? "/api";
const DEFAULT_TIMEOUT_MS = 12_000;

function buildUrl(path: string) {
  return `${API_BASE_URL}${path}`;
}

function createSignal(signal: AbortSignal | null | undefined, timeoutMs: number) {
  return signal ?? AbortSignal.timeout(timeoutMs);
}

export async function requestJson<T>(
  path: string,
  init: RequestInit & { timeoutMs?: number } = {},
): Promise<T> {
  const headers = new Headers(init.headers);
  headers.set("Accept", "application/json");
  if (init.body) {
    headers.set("Content-Type", "application/json");
  }

  const response = await fetch(buildUrl(path), {
    ...init,
    cache: "no-store",
    credentials: "include",
    redirect: "manual",
    headers,
    signal: createSignal(init.signal, init.timeoutMs ?? DEFAULT_TIMEOUT_MS),
  });

  if (response.type === "opaqueredirect" || response.status === 401) {
    window.location.reload();
    return new Promise<T>(() => {});
  }

  if (!response.ok) {
    const errorBody = (await response
      .json()
      .catch(() => ({ error: `Request failed with status ${response.status}` }))) as {
      error?: string;
      issues?: { path: string; code: string }[];
    };

    throw new ApiError(
      errorBody.error ?? `Request failed with status ${response.status}`,
      response.status,
      errorBody.issues,
    );
  }

  if (response.status === 204) return undefined as T;
  return (await response.json()) as T;
}

export function withQuery(
  path: string,
  params: Record<string, number | string | null | undefined>,
) {
  const searchParams = new URLSearchParams();

  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== null && value !== "") {
      searchParams.set(key, String(value));
    }
  }

  const query = searchParams.toString();
  return query ? `${path}?${query}` : path;
}
