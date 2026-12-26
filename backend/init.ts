import { randomBytes } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
const env = readFileSync(".env.example", "utf8")
  .replace(/^SESSION_SECRET=$/m, "SESSION_SECRET=" + randomBytes(48).toString("base64url"))
  .replace(
    /^DATA_ENCRYPTION_KEY=$/m,
    "DATA_ENCRYPTION_KEY=" + randomBytes(32).toString("base64url") + "=",
  );
writeFileSync(".env", env, { mode: 0o600, flag: "wx" });
