import { describe, expect, it, vi } from "vitest";
import { m } from "../messages.ts";
import { useServer } from "../test/render.tsx";
import { ApiError, api, jobQueryString, messageOf } from "./client.ts";

const answer = (body: BodyInit | null, status: number) =>
  vi.stubGlobal("fetch", async () => new Response(body, { status }));

describe("requests", () => {
  it("marks every change, and no read, with the JobHelm header", async () => {
    const server = useServer();
    const [application] = await api.applications();
    if (!application) throw new Error("no application");
    await api.updateApplication(application.id, application);
    await api.setHidden(1, true);
    await api.decide(1, { action: "dismiss" });
    await api.saveAi({ provider: null });
    await api.uploadCv(new File(["text"], "cv.txt"));
    await api.startRefresh();
    await api.removeBoard("greenhouse:tallgrass");

    for (const { method, headers } of server.requests) {
      expect(headers.get("X-JobHelm")).toBe(method === "GET" ? null : "1");
    }
    expect(server.requests.filter(({ method }) => method !== "GET")).toHaveLength(7);
  });

  it("sends a CV as a form, so the browser can set its boundary", async () => {
    const server = useServer();
    await api.uploadCv(new File(["hello"], "my cv.txt"));
    const request = server.requests[0];
    if (!request) throw new Error("no request");
    expect(request.headers.get("Content-Type")).toBeNull();
    const file = (request.body as FormData).get("file") as File;
    expect(file.name).toBe("my cv.txt");
  });

  it("keeps a board key in one piece of the address", async () => {
    const fetch = vi.fn(async () => new Response(null, { status: 204 }));
    vi.stubGlobal("fetch", fetch);
    await api.removeBoard("greenhouse:a/b");
    expect(fetch).toHaveBeenCalledWith("/api/boards/greenhouse%3Aa%2Fb", expect.anything());
  });

  it("sends only the filters that are set", () => {
    expect(
      jobQueryString({
        text: "  nurse ",
        levels: ["entry", "mid"],
        workplaces: [],
        posted_within_days: null,
        include_closed: false,
        include_hidden: true,
        limit: 25,
        offset: 0,
      }),
    ).toBe("?text=nurse&levels=entry%2Cmid&include_hidden=true&limit=25");
  });
});

describe("errors", () => {
  it("passes on the sentence from the server", async () => {
    answer(JSON.stringify({ error: "That board is already on your list." }), 409);
    await expect(api.boards()).rejects.toMatchObject({
      message: "That board is already on your list.",
      status: 409,
    });
  });

  it.each([
    ["not JSON", "<h1>Bad gateway</h1>", 502, m.errors.server],
    ["an empty sentence", '{"error":" "}', 500, m.errors.server],
    ["a missing page", "", 404, m.errors.notFound],
    ["a file over the limit", "", 413, m.errors.tooLarge],
  ])("uses its own words for %s", async (_name, body, status, message) => {
    answer(body, status);
    await expect(api.boards()).rejects.toThrow(message);
  });

  it("does not accept a broken answer as success", async () => {
    answer("<html>", 200);
    await expect(api.boards()).rejects.toThrow(m.errors.server);
  });

  it("says when JobHelm did not answer", async () => {
    vi.stubGlobal("fetch", async () => {
      throw new TypeError("Failed to fetch");
    });
    const error = await api.boards().catch((each: unknown) => each);
    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).unreachable).toBe(true);
    expect(messageOf(error)).toBe(m.errors.unreachable);
  });

  it("never shows the text of an unexpected error", () => {
    expect(messageOf(new Error("x is undefined"))).toBe(m.errors.unexpected);
  });
});
