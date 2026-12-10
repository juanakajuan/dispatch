import { execFileSync } from "node:child_process";
import { dirname, isAbsolute, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const gatePath = resolve(dirname(fileURLToPath(import.meta.url)), "../../scripts/media-gate.sh");

function runMediaGate(cwd, command) {
  try {
    const stdout = execFileSync(gatePath, [cwd, command], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
    });
    return { blocked: false, message: stdout.trim() };
  } catch (err) {
    if (err && typeof err === "object" && err.status === 2) {
      const stderr = typeof err.stderr === "string" ? err.stderr.trim() : "";
      return { blocked: true, message: stderr || "Blocked by media-gate." };
    }
    throw err;
  }
}

function resolveWorkdir(baseDir, input) {
  const raw = typeof input?.workdir === "string" ? input.workdir : "";
  if (!raw) return baseDir;
  return isAbsolute(raw) ? raw : resolve(baseDir, raw);
}

function callKey(event) {
  return event.callID ?? event.id ?? null;
}

export default {
  id: "dispatch.media-gate",
  async setup(ctx) {
    const reminders = new Map();
    await ctx.tool.hook("execute.before", (event) => {
      if (event.tool !== "shell" && event.tool !== "bash") return;
      const command = typeof event.input?.command === "string" ? event.input.command : "";
      if (!command) return;
      const cwd = resolveWorkdir(ctx.location.directory, event.input);
      const result = runMediaGate(cwd, command);
      if (result.blocked) throw new Error(result.message);
      const key = callKey(event);
      if (result.message && key) reminders.set(key, result.message);
    });
    await ctx.tool.hook("execute.after", (event) => {
      const key = callKey(event);
      const reminder = key ? reminders.get(key) : undefined;
      if (!reminder) return;
      reminders.delete(key);
      if (event.status !== "completed" || !event.result) return;
      if (typeof event.result.content === "string") {
        event.result = { ...event.result, content: `${event.result.content}\n\n${reminder}` };
      } else if (Array.isArray(event.result.content)) {
        event.result = {
          ...event.result,
          content: [...event.result.content, { type: "text", text: `\n\n${reminder}` }],
        };
      }
    });
  },
};
