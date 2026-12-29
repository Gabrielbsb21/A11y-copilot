export const CONTRACT_VERSION = "1.0";
export const DEFAULT_TIMEOUT_MS = 30_000;

export interface RunnerRequest {
  contract_version: string;
  url: string;
  timeout_ms: number;
}

export interface EngineMetadata {
  name: string;
  version: string;
}

export interface AxeNodePayload {
  target: string[];
  html: string;
  failure_summary: string | null;
}

export interface AxeViolationPayload {
  id: string;
  impact: string | null;
  help: string;
  description: string;
  help_url: string;
  tags: string[];
  nodes: AxeNodePayload[];
}

export interface RunnerSuccessResponse {
  contract_version: string;
  status: "ok";
  url: string;
  page_title: string | null;
  engine: EngineMetadata;
  violations: AxeViolationPayload[];
}

export interface RunnerErrorDetail {
  code: string;
  message: string;
}

export interface RunnerErrorResponse {
  contract_version: string;
  status: "error";
  error: RunnerErrorDetail;
}

export type RunnerResponse = RunnerSuccessResponse | RunnerErrorResponse;

export class ContractError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = "ContractError";
    this.code = code;
  }
}

export function parseRunnerRequest(rawInput: string): RunnerRequest {
  const trimmed = rawInput.trim();
  if (trimmed.length === 0) {
    throw new ContractError("INVALID_REQUEST", "stdin payload cannot be empty");
  }

  let parsed: unknown;
  try {
    parsed = JSON.parse(trimmed);
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error);
    throw new ContractError(
      "INVALID_REQUEST",
      `stdin payload is not valid JSON: ${detail}`,
    );
  }

  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    throw new ContractError(
      "INVALID_REQUEST",
      "stdin payload must be a JSON object",
    );
  }

  const record = parsed as Record<string, unknown>;

  if (typeof record.contract_version !== "string") {
    throw new ContractError(
      "INVALID_REQUEST",
      "missing required string field `contract_version`",
    );
  }

  if (record.contract_version !== CONTRACT_VERSION) {
    throw new ContractError(
      "UNSUPPORTED_CONTRACT_VERSION",
      `unsupported contract_version '${record.contract_version}' (expected '${CONTRACT_VERSION}')`,
    );
  }

  if (typeof record.url !== "string" || record.url.trim().length === 0) {
    throw new ContractError(
      "INVALID_REQUEST",
      "missing required non-empty string field `url`",
    );
  }

  const url = record.url.trim();
  const supportedPrefixes = ["https://", "http://", "file://"] as const;
  const matchedPrefix = supportedPrefixes.find((prefix) =>
    url.startsWith(prefix),
  );
  if (
    matchedPrefix === undefined ||
    url.slice(matchedPrefix.length).trim().length === 0
  ) {
    throw new ContractError(
      "INVALID_REQUEST",
      `unsupported or malformed URL '${url}' (expected http://, https://, or file://)`,
    );
  }

  let timeoutMs = DEFAULT_TIMEOUT_MS;
  if (record.timeout_ms !== undefined) {
    if (
      typeof record.timeout_ms !== "number" ||
      !Number.isFinite(record.timeout_ms) ||
      record.timeout_ms <= 0
    ) {
      throw new ContractError(
        "INVALID_REQUEST",
        "`timeout_ms` must be a positive finite number",
      );
    }
    timeoutMs = Math.floor(record.timeout_ms);
  }

  return {
    contract_version: record.contract_version,
    url,
    timeout_ms: timeoutMs,
  };
}

export function normalizeTargetSelectors(target: readonly unknown[]): string[] {
  return target
    .map((entry) => {
      if (typeof entry === "string") {
        return entry;
      }
      if (Array.isArray(entry)) {
        return entry.map((segment) => String(segment)).join(" >> ");
      }
      return String(entry);
    })
    .filter((selector) => selector.trim().length > 0);
}
