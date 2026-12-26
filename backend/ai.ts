import { z } from "zod";
import { all, usage } from "./db.ts";
import { dec, fail } from "./security.ts";
import * as prompts from "./prompts.ts";
export const options = z.object({
  model: z.enum(["deepseek-flash", "deepseek-v4-pro"]).default("deepseek-flash"),
  effort: z.enum(["none", "low", "high", "max"]).default("none"),
});
type Mode = keyof typeof prompts;
const tool = (name: string, description: string, properties: object = {}, required: string[] = []) => ({
  type: "function",
  function: {
    name,
    description,
    parameters: { type: "object", properties, required, additionalProperties: false },
  },
});
const str = { type: "string" };
const tools = {
  chat: [
    tool("recent_reminders", "读取最近邮件提醒", { limit: { type: "integer" } }),
    tool("mailbox_status", "读取邮箱检查状态"),
    tool("token_statistics", "读取今日和累计用量"),
  ],
  draft: [tool("record_draft", "保存草稿", { subject: str, body: str }, ["subject", "body"])],
  triage: [
    tool(
      "record_reminder",
      "记录邮件分析",
      {
        uid: str,
        priority: { enum: ["high", "normal", "low"], type: "string" },
        reason: str,
        summary: str,
      },
      ["uid", "priority", "reason"],
    ),
  ],
};
function lookup(id: number, name: string, args: unknown) {
  switch (name) {
    case "recent_reminders": {
      const { limit } = z.object({ limit: z.number().int().default(10) }).parse(args);
      return all(
        "SELECT m.address,r.sender,r.subject,r.reason,r.summary,r.priority,r.created_at FROM reminders r JOIN mailboxes m ON m.id=r.mailbox_id WHERE r.user_id=? AND r.reason<>? ORDER BY r.created_at DESC LIMIT ?",
        id,
        "新验证码邮件，请及时核对",
        Math.min(20, Math.max(1, limit)),
      );
    }
    case "mailbox_status":
      return all(
        "SELECT address,interval_minutes,last_check,last_error IS NOT NULL AS has_error FROM mailboxes WHERE user_id=?",
        id,
      );
    case "token_statistics": {
      const { items, ...stats } = usage(id);
      return stats;
    }
    default:
      throw Error("unknown tool");
  }
}
const completion = z.object({
  choices: z.array(
    z.object({
      message: z.looseObject({
        content: z.string().nullish(),
        tool_calls: z
          .array(
            z.object({
              id: z.string(),
              type: z.literal("function"),
              function: z.object({ name: z.string(), arguments: z.string() }),
            }),
          )
          .nullish(),
      }),
    }),
  ),
  usage: z
    .object({ prompt_tokens: z.number(), completion_tokens: z.number(), total_tokens: z.number() })
    .nullish(),
});
export async function agent(
  mode: Mode,
  id: number,
  key: string | null,
  input: string,
  opts = options.parse({}),
) {
  if (!key) fail(422, "请先设置 DeepSeek API Key");
  const messages: object[] = [{ role: "system", content: prompts[mode] }];
  if (mode === "chat")
    messages.push(
      ...all(
        "SELECT role,content FROM chat_messages WHERE user_id=? ORDER BY id DESC LIMIT 12",
        id,
      ).reverse(),
    );
  messages.push({ role: "user", content: input });
  let tokens: number[] | undefined;
  try {
    for (let i = 0; i < 6; i++) {
      const response = await fetch("https://api.deepseek.com/chat/completions", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: "Bearer " + dec(key) },
        signal: AbortSignal.timeout(mode === "triage" ? 20000 : 90000),
        body: JSON.stringify({
          model: opts.model,
          reasoning_effort: opts.effort,
          thinking: { type: opts.effort === "none" ? "disabled" : "enabled" },
          max_tokens: opts.effort === "none" ? 2048 : opts.effort === "max" ? 16384 : 8192,
          messages,
          tools: tools[mode],
        }),
      });
      if (!response.ok) throw Error();
      const { choices, usage: u } = completion.parse(await response.json());
      if (u)
        tokens = [u.prompt_tokens, u.completion_tokens, u.total_tokens].map(
          (v, j) => v + (tokens?.[j] ?? 0),
        );
      const values = tokens ?? [null, null, null];
      const result = {
        values,
        usage: tokens
          ? { input_tokens: tokens[0], output_tokens: tokens[1], total_tokens: tokens[2] }
          : null,
      };
      const msg = choices[0].message;
      if (mode !== "chat") {
        const call = msg.tool_calls?.find((c) => c.function.name === tools[mode][0].function.name);
        if (!call) throw Error();
        return { ...result, data: JSON.parse(call.function.arguments) as unknown, reply: "" };
      }
      if (!msg.tool_calls?.length && msg.content)
        return { ...result, data: null, reply: msg.content.slice(0, 12000) };
      messages.push(msg);
      for (const call of msg.tool_calls || [])
        messages.push({
          role: "tool",
          tool_call_id: call.id,
          content: JSON.stringify(lookup(id, call.function.name, JSON.parse(call.function.arguments))),
        });
    }
  } catch {
    fail(502, "Agent 暂时无法回复，请稍后重试");
  }
  fail(502, "Agent 调用次数超限");
}
