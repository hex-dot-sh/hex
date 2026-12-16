// The search box of the Hex documentation (DOC12, D210 (c)).
//
// Nothing here is needed to read the site: without this script the form of
// the box goes to /std/all, the list of every item. With it, the first use of
// the box loads /search.json (one entry for each item, module, chapter and
// section, which `docs --build` writes and `docs` serves) and the box shows
// the best matches as one types. Results are made with textContent, never
// with HTML.
(function () {
  "use strict";

  var input = document.getElementById("search-q");
  if (!input || !input.form || !window.fetch) return;
  var form = input.form;

  var LIMIT = 30;
  var INDEX_URL = "/search.json";
  var LIST_URL = "/std/all";

  var index = null; // the prepared entries, once loaded
  var loading = null; // the promise of the load, while there is one
  var shown = []; // the results on screen, as entries

  var box = document.createElement("div");
  box.className = "search-results";
  box.id = "search-results";
  box.hidden = true;
  box.setAttribute("aria-live", "polite");
  form.appendChild(box);

  function lower(text) {
    return String(text || "").toLowerCase();
  }

  // What is searched in an entry: the name alone (a chapter without its
  // number), the name with its module (`array.map`), and the rest, which
  // is the signature, the summary, what the entry is in, and the address,
  // so `from-rust` finds the page at `/guides/from-rust`.
  function prepare(entry) {
    var name = lower(entry.name).replace(/^\d+\.\s+/, "");
    var full =
      entry.kind === "item" && entry.parent
        ? lower(entry.parent) + "." + name
        : name;
    return {
      entry: entry,
      name: name,
      full: full,
      rest: lower(
        [
          entry.signature,
          entry.summary,
          entry.parent,
          entry.itemKind,
          entry.url,
        ].join(" ")
      ),
    };
  }

  function load() {
    if (index) return Promise.resolve();
    if (!loading) {
      loading = fetch(INDEX_URL)
        .then(function (response) {
          if (!response.ok) throw new Error(INDEX_URL + ": " + response.status);
          return response.json();
        })
        .then(function (entries) {
          index = entries.map(prepare);
        })
        .catch(function () {
          loading = null; // the next input or focus tries again
        });
    }
    return loading;
  }

  var KIND_ORDER = { module: 0, item: 1, chapter: 2, lesson: 2, guide: 2, section: 3 };

  // How well an entry fits the query `q` (lower case, one space between the
  // words `terms`): 0 is the best, -1 is no match.
  function score(p, q, terms) {
    if (p.name === q || p.full === q) return 0;
    if (p.name.indexOf(q) === 0 || p.full.indexOf(q) === 0) return 1;
    if (p.full.indexOf(q) !== -1) return 2;
    var inFull = true;
    for (var i = 0; i < terms.length; i++) {
      var inName = p.full.indexOf(terms[i]) !== -1;
      if (!inName && p.rest.indexOf(terms[i]) === -1) return -1;
      if (!inName) inFull = false;
    }
    return inFull ? 3 : 4;
  }

  function search(query) {
    var q = lower(query).replace(/\s+/g, " ").replace(/^ | $/g, "");
    if (q === "") return { results: [], total: 0 };
    var terms = q.split(" ");
    var found = [];
    for (var i = 0; i < index.length; i++) {
      var s = score(index[i], q, terms);
      if (s >= 0) found.push({ p: index[i], score: s });
    }
    found.sort(function (a, b) {
      return (
        a.score - b.score ||
        KIND_ORDER[a.p.entry.kind] - KIND_ORDER[b.p.entry.kind] ||
        a.p.full.length - b.p.full.length ||
        (a.p.full < b.p.full ? -1 : a.p.full > b.p.full ? 1 : 0)
      );
    });
    return {
      results: found.slice(0, LIMIT).map(function (f) {
        return f.p.entry;
      }),
      total: found.length,
    };
  }

  // Only an address of the site itself is followed.
  function safe(url) {
    return typeof url === "string" && url.charAt(0) === "/" && url.charAt(1) !== "/";
  }

  function firstLine(text) {
    var line = String(text || "").split("\n")[0];
    return line.length > 100 ? line.slice(0, 97) + "..." : line;
  }

  function label(entry) {
    return entry.kind === "item" ? entry.parent + "." + entry.name : entry.name;
  }

  function what(entry) {
    if (entry.kind === "item") return (entry.itemKind || "item") + " in " + entry.parent;
    if (entry.kind === "module") return "module";
    return entry.parent || entry.kind;
  }

  function note(text, listLink) {
    box.textContent = "";
    var p = document.createElement("p");
    p.className = "note";
    p.textContent = text;
    if (listLink) {
      var a = document.createElement("a");
      a.href = LIST_URL;
      a.textContent = "All items";
      p.appendChild(document.createTextNode(" "));
      p.appendChild(a);
    }
    box.appendChild(p);
    box.hidden = false;
    shown = [];
  }

  function show(found) {
    if (found.results.length === 0) {
      note("Nothing found.", true);
      return;
    }
    box.textContent = "";
    var list = document.createElement("ul");
    found.results.forEach(function (entry) {
      if (!safe(entry.url)) return;
      var li = document.createElement("li");
      var a = document.createElement("a");
      a.href = entry.url;
      var name = document.createElement("span");
      name.className = "name";
      name.textContent = label(entry);
      var kind = document.createElement("span");
      kind.className = "kind";
      kind.textContent = what(entry);
      a.appendChild(name);
      a.appendChild(kind);
      if (entry.signature) {
        var sig = document.createElement("code");
        sig.className = "sig";
        sig.textContent = firstLine(entry.signature);
        a.appendChild(sig);
      }
      if (entry.summary) {
        var sum = document.createElement("span");
        sum.className = "summary";
        sum.textContent = entry.summary;
        a.appendChild(sum);
      }
      li.appendChild(a);
      list.appendChild(li);
    });
    box.appendChild(list);
    if (found.total > found.results.length) {
      var more = document.createElement("p");
      more.className = "note";
      more.textContent =
        "The first " + found.results.length + " of " + found.total + ". Type more to narrow them.";
      box.appendChild(more);
    }
    box.hidden = false;
    shown = found.results;
  }

  function close() {
    box.hidden = true;
    box.textContent = "";
    shown = [];
  }

  // The query as it is now. A load draws its result only when the box still
  // holds the query it was started for (a later input has its own call), and
  // it never starts another load: a failed one is tried again by the next
  // input or focus of the user, one fetch each, not by itself.
  function update() {
    var query = input.value;
    if (lower(query).replace(/\s+/g, "") === "") {
      close();
      return;
    }
    if (index) {
      show(search(query));
      return;
    }
    note("Loading...", false);
    load().then(function () {
      if (input.value !== query) return;
      if (index) show(search(query));
      else note("The search index could not be loaded.", true);
    });
  }

  input.addEventListener("focus", load);
  input.addEventListener("input", update);

  input.addEventListener("keydown", function (event) {
    if (event.key === "ArrowDown") {
      var first = box.querySelector("a");
      if (first) {
        event.preventDefault();
        first.focus();
      }
    } else if (event.key === "Escape") {
      close();
    } else if (event.key === "Enter" && shown.length > 0 && safe(shown[0].url)) {
      // The best match; with none, the form goes to the list of all items.
      event.preventDefault();
      window.location.href = shown[0].url;
    }
  });

  box.addEventListener("keydown", function (event) {
    var links = Array.prototype.slice.call(box.querySelectorAll("a"));
    var at = links.indexOf(document.activeElement);
    if (event.key === "ArrowDown" && at >= 0 && at < links.length - 1) {
      event.preventDefault();
      links[at + 1].focus();
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      if (at > 0) links[at - 1].focus();
      else input.focus();
    } else if (event.key === "Escape") {
      close();
      input.focus();
    }
  });

  document.addEventListener("click", function (event) {
    if (!form.contains(event.target)) close();
  });

  // The form of a page without the script goes to `/std/all?q=...`; with it,
  // the query is put back in the box, so that the results are not lost.
  var initial = new URLSearchParams(window.location.search).get("q");
  if (initial) {
    input.value = initial;
    update();
  }

  // `/` goes to the box from anywhere that is not a field.
  document.addEventListener("keydown", function (event) {
    var target = event.target;
    var typing =
      target &&
      (target.isContentEditable || /^(input|textarea|select)$/i.test(target.tagName));
    if (event.key === "/" && !typing && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      input.focus();
    }
  });
})();
