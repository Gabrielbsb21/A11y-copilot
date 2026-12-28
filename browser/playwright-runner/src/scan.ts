import { AxeBuilder } from "@axe-core/playwright";
import { chromium, type Browser, type BrowserContext } from "playwright";
import {
  CONTRACT_VERSION,
  ContractError,
  normalizeTargetSelectors,
  parseRunnerRequest,
  type AxeViolationPayload,
  type RunnerErrorResponse,
  type RunnerSuccessResponse,
} from "./contract.ts";

async function readStdin(): Promise<string> {
  const chunks: Buffer[] = [];
  for await (const chunk of process.stdin) {
    chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(String(chunk)));
  }
  return Buffer.concat(chunks).toString("utf8");
}

function writeJsonStdout(payload: RunnerSuccessResponse | RunnerErrorResponse): void {
  process.stdout.write(`${JSON.stringify(payload)}\n`);
}

function classifyError(error: unknown): { code: string; message: string } {
  if (error instanceof ContractError) {
    return { code: error.code, message: error.message };
  }

  if (error instanceof Error) {
    const message = error.message;
    if (
      error.name === "TimeoutError" ||
      message.toLowerCase().includes("timeout")
    ) {
      return { code: "TIMEOUT", message };
    }
    if (
      message.includes("net::ERR_") ||
      message.includes("page.goto:") ||
      message.includes("Cannot navigate")
    ) {
      return { code: "NAVIGATION_FAILED", message };
    }
    return { code: "RUNNER_ERROR", message };
  }

  return { code: "RUNNER_ERROR", message: String(error) };
}

async function run(): Promise<void> {
  const rawInput = await readStdin();
  const request = parseRunnerRequest(rawInput);

  let browser: Browser | null = null;
  let context: BrowserContext | null = null;

  try {
    browser = await chromium.launch({ headless: true });
    context = await browser.newContext();
    const page = await context.newPage();
    page.setDefaultTimeout(request.timeout_ms);

    await page.goto(request.url, {
      waitUntil: "load",
      timeout: request.timeout_ms,
    });

    const rawTitle = (await page.title()).trim();
    const pageTitle = rawTitle.length > 0 ? rawTitle : null;

    const results = await new AxeBuilder({ page }).analyze();

    const violations: AxeViolationPayload[] = results.violations.map(
      (violation) => ({
        id: violation.id,
        impact: violation.impact ?? null,
        help: violation.help,
        description: violation.description,
        help_url: violation.helpUrl,
        tags: violation.tags,
        nodes: violation.nodes.map((node) => ({
          target: normalizeTargetSelectors(node.target),
          html: node.html,
          failure_summary: node.failureSummary ?? null,
        })),
      }),
    );

    const response: RunnerSuccessResponse = {
      contract_version: CONTRACT_VERSION,
      status: "ok",
      url: request.url,
      page_title: pageTitle,
      engine: {
        name: results.testEngine.name || "axe-core",
        version: results.testEngine.version || "unknown",
      },
      violations,
    };

    writeJsonStdout(response);
  } finally {
    if (context !== null) {
      await context.close().catch((closeErr: unknown) => {
        process.stderr.write(`warning: failed to close browser context: ${String(closeErr)}\n`);
      });
    }
    if (browser !== null) {
      await browser.close().catch((closeErr: unknown) => {
        process.stderr.write(`warning: failed to close browser: ${String(closeErr)}\n`);
      });
    }
  }
}

run().catch((error: unknown) => {
  const { code, message } = classifyError(error);
  const stack = error instanceof Error && error.stack ? error.stack : String(error);
  process.stderr.write(`[playwright-runner] ${code}: ${stack}\n`);

  const response: RunnerErrorResponse = {
    contract_version: CONTRACT_VERSION,
    status: "error",
    error: { code, message },
  };
  writeJsonStdout(response);
  process.exitCode = 1;
});
