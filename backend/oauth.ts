import { Router } from "express";
import { z } from "zod";
import { type Box, one, now, run } from "./db.ts";
import { email, dec, enc, random, digest, fail, origin } from "./security.ts";
const configs = {
  google: {
    authorize: "https://accounts.google.com/o/oauth2/v2/auth",
    token: "https://oauth2.googleapis.com/token",
    scope: "https://mail.google.com/",
  },
  microsoft: {
    authorize: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
    token: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
    scope: "offline_access https://outlook.office.com/IMAP.AccessAsUser.All",
  },
};
type Provider = keyof typeof configs;
function config(p: Provider) {
  const key = p.toUpperCase();
  const client_id = process.env[key + "_CLIENT_ID"],
    client_secret = process.env[key + "_CLIENT_SECRET"];
  if (!origin || !client_id || !client_secret) fail(503, "管理员尚未配置 OAuth");
  return {
    ...configs[p],
    client_id,
    client_secret,
    redirect_uri: origin + "/api/oauth/" + p + "/callback",
  };
}
async function exchange(p: Provider, params: Record<string, string>) {
  const { client_id, client_secret, token } = config(p);
  const r = await fetch(token, {
    method: "POST",
    body: new URLSearchParams({ client_id, client_secret, ...params }),
    signal: AbortSignal.timeout(20000),
  });
  if (!r.ok) throw Error("OAuth failed");
  return z
    .object({ access_token: z.string(), refresh_token: z.string().optional() })
    .parse(await r.json());
}
export async function credentials(b: Box) {
  const user = b.address;
  if (b.provider === "qq") return { user, pass: dec(b.secret) };
  const data = await exchange(b.provider, {
    grant_type: "refresh_token",
    refresh_token: dec(b.secret),
    scope: configs[b.provider].scope,
  });
  if (data.refresh_token) run("UPDATE mailboxes SET secret=? WHERE id=?", enc(data.refresh_token), b.id);
  return { user, accessToken: data.access_token };
}
const provider = z.enum(["google", "microsoft"]);
export const callback = Router(),
  oauth = Router();
oauth.post("/oauth/:provider/start", (req, res) => {
  const p = provider.parse(req.params.provider),
    address = email.parse(req.body?.address);
  const { client_id, authorize, scope, redirect_uri } = config(p);
  const state = random();
  run(
    "INSERT INTO oauth_states VALUES(?,?,?,?,?)",
    digest(state),
    req.account.id,
    p,
    address,
    now() + 600,
  );
  const params = new URLSearchParams({
    client_id,
    scope,
    redirect_uri,
    response_type: "code",
    state,
    login_hint: address,
  });
  if (p === "google") {
    params.set("access_type", "offline");
    params.set("prompt", "consent");
  }
  res.json({ url: authorize + "?" + params });
});
callback.get("/oauth/:provider/callback", async (req, res) => {
  try {
    const p = provider.parse(req.params.provider);
    const { code, state } = z
      .object({ code: z.string().min(1), state: z.string().min(1), error: z.undefined().optional() })
      .parse(req.query);
    const row = one<{ user_id: number; address: string }>(
      "DELETE FROM oauth_states WHERE state_hash=? AND provider=? AND expires_at>? RETURNING user_id,address",
      digest(state),
      p,
      now(),
    );
    if (!row) throw Error();
    const data = await exchange(p, {
      grant_type: "authorization_code",
      code,
      redirect_uri: config(p).redirect_uri,
    });
    if (!data.refresh_token) throw Error();
    run(
      "INSERT INTO mailboxes(user_id,provider,address,secret,next_check) VALUES(?,?,?,?,?) ON CONFLICT(user_id,provider,address) DO UPDATE SET secret=excluded.secret,next_check=excluded.next_check",
      row.user_id,
      p,
      row.address,
      enc(data.refresh_token),
      now(),
    );
    res.redirect("/?oauth=success");
  } catch {
    res.redirect("/?oauth=failed");
  }
});
