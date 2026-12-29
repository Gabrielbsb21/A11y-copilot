import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  CONTRACT_VERSION,
  ContractError,
  DEFAULT_TIMEOUT_MS,
  normalizeTargetSelectors,
  parseRunnerRequest,
} from "./contract.ts";

describe("parseRunnerRequest", () => {
  it("parses valid requests and applies default timeout", () => {
    const req = parseRunnerRequest(
      JSON.stringify({
        contract_version: CONTRACT_VERSION,
        url: "  https://example.com/app  ",
      }),
    );

    assert.deepEqual(req, {
      contract_version: "1.0",
      url: "https://example.com/app",
      timeout_ms: DEFAULT_TIMEOUT_MS,
    });
  });

  it("floors valid custom timeout_ms and accepts file:// URLs", () => {
    const req = parseRunnerRequest(
      JSON.stringify({
        contract_version: CONTRACT_VERSION,
        url: "file:///fixtures/ambiguous-buttons.html",
        timeout_ms: 12345.9,
      }),
    );

    assert.equal(req.timeout_ms, 12345);
    assert.equal(req.url, "file:///fixtures/ambiguous-buttons.html");
  });

  it("rejects unsupported contract versions with UNSUPPORTED_CONTRACT_VERSION", () => {
    assert.throws(
      () =>
        parseRunnerRequest(
          JSON.stringify({
            contract_version: "2.0",
            url: "https://example.com",
          }),
        ),
      (err: unknown) =>
        err instanceof ContractError &&
        err.code === "UNSUPPORTED_CONTRACT_VERSION",
    );
  });

  it("rejects empty, unsupported, or bare scheme-only URLs", () => {
    for (const badUrl of ["", "   ", "ftp://example.com", "https://", "http://   ", "file://"]) {
      assert.throws(
        () =>
          parseRunnerRequest(
            JSON.stringify({
              contract_version: CONTRACT_VERSION,
              url: badUrl,
            }),
          ),
        (err: unknown) =>
          err instanceof ContractError && err.code === "INVALID_REQUEST",
      );
    }
  });

  it("rejects invalid JSON and non-positive timeout_ms", () => {
    assert.throws(
      () => parseRunnerRequest("{bad-json"),
      (err: unknown) =>
        err instanceof ContractError && err.code === "INVALID_REQUEST",
    );

    assert.throws(
      () =>
        parseRunnerRequest(
          JSON.stringify({
            contract_version: CONTRACT_VERSION,
            url: "https://example.com",
            timeout_ms: 0,
          }),
        ),
      (err: unknown) =>
        err instanceof ContractError && err.code === "INVALID_REQUEST",
    );
  });
});

describe("normalizeTargetSelectors", () => {
  it("normalizes flat and nested iframe/shadow selectors", () => {
    assert.deepEqual(
      normalizeTargetSelectors([
        "#fav-btn",
        ["iframe#checkout", "#pay-btn"],
        "   ",
      ]),
      ["#fav-btn", "iframe#checkout >> #pay-btn"],
    );
  });
});
