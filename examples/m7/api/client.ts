// The client of the route contract `Contract.Api.t` of `api` 0.1.0,
// written by `hex api ts`. Run the command again rather than edit it.

export type Expense = {
  id: number;
  title: string;
  amount: number;
  payer: string;
  kind: Kind;
};

export type Create = {
  title: string;
  amount: number;
  payer: string;
  kind?: Kind;
};

export type Error = {
  path: string;
  rule: string;
  message: string;
};

export type Kind = "Food" | "Travel" | "Home" | "Other";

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
  list(): Promise<Result<Expense[], CallError>>;
  create(body: Create): Promise<Result<Result<Expense, Error[]>, CallError>>;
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
    list: () =>
      call<Expense[]>("GET", () => "/api/expenses", undefined, false),
    create: (body) =>
      call<Result<Expense, Error[]>>("POST", () => "/api/expenses", body, true),
  };
}
