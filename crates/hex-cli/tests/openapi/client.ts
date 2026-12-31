// The client of the route contract `Api.t` of `todo` 1.2.0,
// written by `hex api ts`. Run the command again rather than edit it.

export type Note = {
  id: number;
  display_name: string;
  contact?: string;
  tags: NoteTag[];
};

export type NoteTag = {
  label: string;
};

export type Todo = {
  id: number;
  title: string;
  done_at?: string;
  tag: TodoTag;
  owner: Note;
};

export type TodoTag = "Urgent" | "Later" | { tag: "Custom"; value: string };

export type Create = {
  title: string;
  priority: number;
  list: "work" | "home";
  color?: string;
};

export type Rejected = "TitleEmpty" | { tag: "TitleTooLong"; value: { max: number } };

/** The answer of a call, or why it failed. */
export type Result<T, E> = { ok: true; value: T } | { ok: false; error: E };

/**
 * Why a call failed, as `Http.callError` says it in Hex: the request was
 * not sent or its answer not read, the status was not 2xx (or a 422 whose
 * body is not JSON), or the body is not JSON.
 */
export type CallError =
  | { kind: "transport"; error: unknown }
  | { kind: "status"; status: number; body: string }
  | { kind: "decode"; error: unknown };

export type Client = {
  user(params: { id: number }): Promise<Result<Note, CallError>>;
  todos(params?: { q?: string; page?: number }): Promise<Result<Todo[], CallError>>;
  addTodo(body: Create): Promise<Result<Result<Todo, Rejected>, CallError>>;
  rename(params: { id: number }, body: Create): Promise<Result<Todo, CallError>>;
  remove(params: { id: number }): Promise<Result<boolean, CallError>>;
};

type Scalar = string | number | boolean | undefined;

/**
 * `value` in a path. An empty one, `.` and `..` have no address: `fetch`
 * reads `/users/..` as `/`, also percent-encoded, which is another route.
 */
function segment(value: Scalar): string {
  const text = String(value);
  if (text === "" || text === "." || text === "..") {
    throw new TypeError(`the path of a route cannot carry the parameter "${text}"`);
  }
  return encodeURIComponent(text);
}

/** The query string of `pairs`, without those that are `undefined`. */
function query(pairs: [string, Scalar][]): string {
  const search = new URLSearchParams();
  for (const [key, value] of pairs) {
    if (value !== undefined) search.append(key, String(value));
  }
  const text = search.toString();
  return text === "" ? "" : `?${text}`;
}

/**
 * The client of the service at `baseUrl`: one function per route of the
 * contract, which takes the route's parameters, then its body, and sends
 * the request with `fetchFn`. An answer that is a `result` in Hex comes
 * back whole inside `ok: true`: its error is the body of a 422.
 */
export function createClient(
  baseUrl: string,
  fetchFn: typeof fetch = globalThis.fetch,
): Client {
  const base = baseUrl.replace(/\/+$/, "");
  async function call<T>(
    method: string,
    path: () => string,
    body: unknown,
    refusable: boolean,
  ): Promise<Result<T, CallError>> {
    let status: number;
    let text: string;
    try {
      const response = await fetchFn(
        base + path(),
        body === undefined
          ? { method }
          : {
              method,
              headers: { "content-type": "application/json" },
              body: JSON.stringify(body),
            },
      );
      status = response.status;
      text = await response.text();
    } catch (error) {
      return { ok: false, error: { kind: "transport", error } };
    }
    const refused = refusable && status === 422;
    if ((status < 200 || status > 299) && !refused) {
      return { ok: false, error: { kind: "status", status, body: text } };
    }
    let value: unknown;
    try {
      value = JSON.parse(text);
    } catch (error) {
      return refused
        ? { ok: false, error: { kind: "status", status, body: text } }
        : { ok: false, error: { kind: "decode", error } };
    }
    if (!refusable) return { ok: true, value: value as T };
    const answer = refused
      ? { ok: false, error: value }
      : { ok: true, value };
    return { ok: true, value: answer as T };
  }
  return {
    user: (params) =>
      call<Note>("GET", () => `/users/${segment(params.id)}`, undefined, false),
    todos: (params = {}) =>
      call<Todo[]>("GET", () => "/todos" + query([["q", params.q], ["page", params.page]]), undefined, false),
    addTodo: (body) =>
      call<Result<Todo, Rejected>>("POST", () => "/todos", body, true),
    rename: (params, body) =>
      call<Todo>("PUT", () => `/todos/${segment(params.id)}`, body, false),
    remove: (params) =>
      call<boolean>("DELETE", () => `/todos/${segment(params.id)}`, undefined, false),
  };
}
