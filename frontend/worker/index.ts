import { createRemoteJWKSet, errors, jwtVerify } from "jose";

interface Env {
  API: { fetch(request: Request): Promise<Response> };
  CLOUDFLARE_ACCESS_DOMAIN: string;
  CLOUDFLARE_ACCESS_AUD: string;
}

let certs: { issuer: string; keys: ReturnType<typeof createRemoteJWKSet> } | undefined;

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    if (url.pathname !== "/api" && !url.pathname.startsWith("/api/")) {
      return new Response("Not found", { status: 404 });
    }

    const token = request.headers.get("Cf-Access-Jwt-Assertion");
    if (!token) return new Response("Unauthorized", { status: 401 });

    const issuer = env.CLOUDFLARE_ACCESS_DOMAIN;
    if (certs?.issuer !== issuer) {
      certs = { issuer, keys: createRemoteJWKSet(new URL("/cdn-cgi/access/certs", issuer)) };
    }
    let subject;
    try {
      const { payload } = await jwtVerify(token, certs.keys, {
        issuer,
        audience: env.CLOUDFLARE_ACCESS_AUD,
        algorithms: ["RS256"],
        requiredClaims: ["exp", "sub"],
      });
      subject = payload.sub;
    } catch (error) {
      if (
        error instanceof errors.JWTInvalid ||
        error instanceof errors.JWTClaimValidationFailed ||
        error instanceof errors.JWTExpired ||
        error instanceof errors.JWSInvalid ||
        error instanceof errors.JWSSignatureVerificationFailed ||
        error instanceof errors.JWKSNoMatchingKey ||
        error instanceof errors.JOSEAlgNotAllowed
      ) {
        return new Response("Forbidden", { status: 403 });
      }
      throw error;
    }
    if (typeof subject !== "string" || !subject) return new Response("Forbidden", { status: 403 });

    url.pathname = url.pathname.slice("/api".length) || "/";
    const headers = new Headers(request.headers);
    for (const name of ["connection", "host", "cookie", "cf-access-jwt-assertion"]) {
      headers.delete(name);
    }
    headers.set("x-authenticated-user-id", subject);
    const body = request.body ? await request.arrayBuffer() : null;
    return env.API.fetch(new Request(url, { method: request.method, headers, body }));
  },
};
