import cloudflareAccessPlugin from "@cloudflare/pages-plugin-cloudflare-access";

const API_PREFIX = "/api";
const INTERNAL_USER_ID_HEADER = "x-authenticated-user-id";
const STRIPPED_HEADERS = new Set([
  "connection",
  "content-length",
  "cf-access-jwt-assertion",
  "host",
  INTERNAL_USER_ID_HEADER,
]);

function accessConfig(env) {
  const domain = env.CLOUDFLARE_ACCESS_DOMAIN;
  const aud = env.CLOUDFLARE_ACCESS_AUD;

  if (typeof domain !== "string" || domain.length === 0) {
    return null;
  }

  if (typeof aud !== "string" || aud.length === 0) {
    return null;
  }

  return { domain, aud };
}

function forwardedHeaders(request, userId) {
  const headers = new Headers();

  for (const [name, value] of request.headers) {
    if (STRIPPED_HEADERS.has(name.toLowerCase())) {
      continue;
    }
    headers.set(name, value);
  }

  headers.set(INTERNAL_USER_ID_HEADER, userId);

  return headers;
}

function verifiedUserId(context) {
  const userId = context.data?.cloudflareAccess?.JWT?.payload?.sub;
  return typeof userId === "string" && userId.length > 0 ? userId : null;
}

async function toWorkerRequest(request, userId) {
  const incomingUrl = new URL(request.url);
  const workerUrl = new URL(incomingUrl);
  const workerPath = incomingUrl.pathname.startsWith(API_PREFIX)
    ? incomingUrl.pathname.slice(API_PREFIX.length) || "/"
    : incomingUrl.pathname;

  workerUrl.pathname = workerPath;
  const init = {
    method: request.method,
    headers: forwardedHeaders(request, userId),
  };

  if (request.method !== "GET" && request.method !== "HEAD") {
    init.body = await request.arrayBuffer();
  }

  return new Request(workerUrl, init);
}

async function requireAccess(context) {
  const config = accessConfig(context.env);
  if (!config) {
    return new Response("cloudflare_access_not_configured", { status: 500 });
  }

  return cloudflareAccessPlugin(config)(context);
}

async function proxyRequest(context) {
  const userId = verifiedUserId(context);
  if (!userId) {
    return new Response("unauthorized", { status: 401 });
  }

  return context.env.API.fetch(await toWorkerRequest(context.request, userId));
}

export const onRequest = [requireAccess, proxyRequest];
