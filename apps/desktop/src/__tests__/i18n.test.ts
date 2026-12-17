import { describe, expect, it } from "vitest";
import { MESSAGES, t } from "../lib/i18n";

describe("i18n bilingual dictionary (en / zh)", () => {
  it("has identical key sets across English and Chinese", () => {
    const enKeys = Object.keys(MESSAGES.en).sort();
    const zhKeys = Object.keys(MESSAGES.zh).sort();
    expect(zhKeys).toEqual(enKeys);
  });

  it("has non-empty translations for every key", () => {
    for (const [k, v] of Object.entries(MESSAGES.en)) {
      expect(v.trim().length, `en.${k}`).toBeGreaterThan(0);
    }
    for (const [k, v] of Object.entries(MESSAGES.zh)) {
      expect(v.trim().length, `zh.${k}`).toBeGreaterThan(0);
    }
  });

  it("translates cleanly via t()", () => {
    expect(t("en", "navMatrix")).toBe("Matrix");
    expect(t("zh", "navMatrix")).toBe("分发矩阵");
  });
});
