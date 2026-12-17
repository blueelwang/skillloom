import { describe, expect, it } from "vitest";
import { classifyDiffLine } from "../components/DiffViewer";

describe("DiffViewer line classification", () => {
  it("classifies unified diff prefixes accurately", () => {
    expect(classifyDiffLine("--- a/SKILL.md")).toBe("header");
    expect(classifyDiffLine("+++ b/SKILL.md")).toBe("header");
    expect(classifyDiffLine("@@ -1,3 +1,3 @@")).toBe("hunk");
    expect(classifyDiffLine("+added line")).toBe("add");
    expect(classifyDiffLine("-removed line")).toBe("remove");
    expect(classifyDiffLine(" unchanged context")).toBe("context");
  });
});
