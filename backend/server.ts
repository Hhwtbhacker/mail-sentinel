import express, { type ErrorRequestHandler } from "express";
import cookies from "cookie-parser";
import { z } from "zod";
import { auth } from "./security.ts";
import { callback, oauth } from "./oauth.ts";
import { assistant } from "./assistant.ts";
import { mail } from "./mail.ts";
import { schedule } from "./monitor.ts";
import { resolve } from "node:path";
export const app = express();
app.disable("x-powered-by");
app.use(express.json({ limit: "128kb" }), cookies());
app.get("/", (_, res) => res.sendFile(resolve("web/index.html")));
app.get("/health", (_, res) => res.json({ ok: true }));
app.use("/assets", express.static("web"));
app.use("/api", callback, auth, oauth, mail, assistant);
app.use((_, res) => res.status(404).json({ detail: "路径不存在" }));
const errors: ErrorRequestHandler = (err, req, res, next) => {
  if (err instanceof z.ZodError) {
    res
      .status(422)
      .json({ detail: "请求参数无效：" + err.issues.map((i) => i.path.join(".")).join(", ") });
    return;
  }
  if (!err.status) console.error("请求失败", req.method, req.path, err.code || err.name);
  res.status(err.status || 500).json({ detail: err.detail || "请求失败" });
};
app.use(errors);
if (import.meta.main) {
  const port = Number(process.env.PORT || 8000);
  const server = app.listen(port, process.env.HOST || "127.0.0.1", () =>
    console.log("Mail Sentinel TS running on port", port),
  );
  const stop = schedule();
  for (const signal of ["SIGINT", "SIGTERM"])
    process.once(signal, () => {
      stop();
      server.close();
    });
}
