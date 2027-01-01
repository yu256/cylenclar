import { exportJWK, generateKeyPair, SignJWT } from "jose";
import { afterAll, beforeAll, expect, it, vi } from "vitest";
import worker from "./index";

const issuer = "https://team.cloudflareaccess.com";
const audience = "calendar";
const subject = "00000000-0000-4000-8000-000000000002";
const keys = await generateKeyPair("RS256");
const claims = { iss: issuer, aud: audience, sub: subject, exp: 4102444800 };

beforeAll(async () => {
  const jwk = await exportJWK(keys.publicKey);
  vi.stubGlobal("fetch", async (url: string) => {
    expect(String(url)).toBe(issuer + "/cdn-cgi/access/certs");
    return Response.json({ keys: [jwk] });
  });
});
afterAll(() => vi.unstubAllGlobals());

function apiRequest(token?: string) {
  const headers = new Headers({
    "x-authenticated-user-id": "untrusted",
    "Content-Type": "application/json",
    Cookie: "CF_Authorization=private",
  });
  if (token) headers.set("Cf-Access-Jwt-Assertion", token);
  return new Request("https://calendar.example.com/api/events?day=1", {
    headers,
    method: "POST",
    body: '{"title":"予定"}',
  });
}

function environment() {
  return {
    CLOUDFLARE_ACCESS_DOMAIN: issuer,
    CLOUDFLARE_ACCESS_AUD: audience,
    API: { fetch: vi.fn(async (_request: Request) => new Response("saved", { status: 201 })) },
  };
}

it("forwards only the verified identity and preserves the API request and response", async () => {
  const token = await new SignJWT(claims)
    .setProtectedHeader({ alg: "RS256" })
    .sign(keys.privateKey);
  const env = environment();
  const result = await worker.fetch(apiRequest(token), env);
  const [[request]] = env.API.fetch.mock.calls;
  expect([result.status, await result.text()]).toEqual([201, "saved"]);
  expect([request.url, request.method, await request.json()]).toEqual([
    "https://calendar.example.com/events?day=1",
    "POST",
    { title: "予定" },
  ]);
  expect(request.headers.get("x-authenticated-user-id")).toBe(subject);
  expect(request.headers.has("cookie")).toBe(false);
  expect(request.headers.has("cf-access-jwt-assertion")).toBe(false);
});

it.each([
  ["missing token", undefined, 401],
  ["another application", { ...claims, aud: "other" }, 403],
  ["another issuer", { ...claims, iss: "https://other.cloudflareaccess.com" }, 403],
  ["expired token", { ...claims, exp: 1 }, 403],
  ["empty subject", { ...claims, sub: "" }, 403],
] as const)("does not contact the API for %s", async (_, payload, status) => {
  const token =
    payload &&
    (await new SignJWT(payload).setProtectedHeader({ alg: "RS256" }).sign(keys.privateKey));
  const env = environment();
  expect((await worker.fetch(apiRequest(token), env)).status).toBe(status);
  expect(env.API.fetch).not.toHaveBeenCalled();
});

it("rejects a token signed outside the configured Access team", async () => {
  const other = await generateKeyPair("RS256");
  const token = await new SignJWT(claims)
    .setProtectedHeader({ alg: "RS256" })
    .sign(other.privateKey);
  const env = environment();
  expect((await worker.fetch(apiRequest(token), env)).status).toBe(403);
  expect(env.API.fetch).not.toHaveBeenCalled();
});
