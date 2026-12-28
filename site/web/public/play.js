// Run on the documentation (D352).
//
// Each figure.example.run is a program. Its button sends the text of the
// editors in its group to POST /run and writes the output under the button.
// The editor is a textarea over the same code in colour, which this script
// colours again as it is typed. Without this script the program is still on
// the page, in colour. Nothing is written with HTML: the output and the
// colours are text nodes.
(function () {
  "use strict";

  if (!window.fetch) return;

  // Where a program is sent: `data-run` of this script's tag, when another
  // server than the one of the page answers.
  var tag = document.currentScript;
  var runUrl = (tag && tag.getAttribute("data-run")) || "/run";

  // The colours of the editor. This is `Highlight.tokens` of the site
  // (src/highlight.hex) again, for the text as it is typed: the same
  // kinds, the same classes. What it does not know is plain text.
  var KEYWORDS = {};
  "and as break continue derive downto else false for if impl in include let module mut opaque open pub rec return self switch to trait true type where while"
    .split(" ")
    .forEach(function (word) {
      KEYWORDS[word] = true;
    });

  function isDigit(c) {
    return c >= "0" && c <= "9";
  }
  function isHexDigit(c) {
    return isDigit(c) || (c >= "a" && c <= "f") || (c >= "A" && c <= "F");
  }
  function isIdentStart(c) {
    return (c >= "a" && c <= "z") || (c >= "A" && c <= "Z") || c === "_";
  }
  function isIdentPart(c) {
    return isIdentStart(c) || isDigit(c);
  }

  function tokens(code) {
    var n = code.length;
    function at(i) {
      return i >= 0 && i < n ? code.charAt(i) : "\u0000";
    }
    function nameEnd(i) {
      while (isIdentPart(at(i))) i++;
      return i;
    }
    function blockCommentEnd(i) {
      var depth = 1;
      var j = i + 2;
      while (depth > 0 && j < n) {
        if (at(j) === "/" && at(j + 1) === "*") {
          depth++;
          j += 2;
        } else if (at(j) === "*" && at(j + 1) === "/") {
          depth--;
          j += 2;
        } else {
          j++;
        }
      }
      return j > n ? n : j;
    }
    function stringEnd(i) {
      var j = i + 1;
      while (j < n) {
        var c = at(j);
        if (c === "\\") {
          j += 2;
        } else if (c === '"') {
          return j + 1;
        } else {
          j++;
        }
      }
      return n;
    }
    // Where this part of a template ends, and whether a `${` follows.
    function templateEnd(i, first) {
      var j = first ? i + 1 : i;
      while (j < n) {
        var c = at(j);
        if (c === "\\") {
          j += 2;
        } else if (c === "`") {
          return [j + 1, false];
        } else if (c === "$" && at(j + 1) === "{") {
          return [j, true];
        } else {
          j++;
        }
      }
      return [n, false];
    }
    function numberEnd(i) {
      var marker = at(i + 1);
      var j = i;
      if (at(i) === "0" && (marker === "x" || marker === "o" || marker === "b")) {
        j = i + 2;
        while (
          (marker === "x" && isHexDigit(at(j))) ||
          (marker !== "x" && isDigit(at(j))) ||
          at(j) === "_"
        )
          j++;
      } else {
        while (isDigit(at(j)) || at(j) === "_") j++;
        if (at(j) === "." && isDigit(at(j + 1))) {
          j++;
          while (isDigit(at(j)) || at(j) === "_") j++;
        }
        var e = at(j);
        if (e === "e" || e === "E") {
          var sign = at(j + 1);
          var k = sign === "+" || sign === "-" ? j + 2 : j + 1;
          if (isDigit(at(k))) {
            j = k;
            while (isDigit(at(j)) || at(j) === "_") j++;
          }
        }
      }
      var ending = at(j);
      if (
        (ending === "i" || ending === "u" || ending === "f") &&
        isDigit(at(j + 1))
      ) {
        j++;
        while (isDigit(at(j))) j++;
      }
      return j;
    }
    function scan(i) {
      var c = at(i);
      var next = at(i + 1);
      var j;
      if (c === "/" && next === "/") {
        j = i;
        while (j < n && at(j) !== "\n") j++;
        return ["comment", j];
      }
      if (c === "/" && next === "*") {
        var doc = at(i + 2) === "*" && at(i + 3) !== "/";
        return [doc ? "doc" : "comment", blockCommentEnd(i)];
      }
      if (c === '"') return ["string", stringEnd(i)];
      if (isDigit(c)) return ["number", numberEnd(i)];
      if (isIdentStart(c)) {
        var stop = nameEnd(i);
        if (Object.prototype.hasOwnProperty.call(KEYWORDS, code.slice(i, stop)))
          return ["keyword", stop];
        if (c >= "A" && c <= "Z") return ["upper", stop];
        return ["", stop];
      }
      if (c === "@" && isIdentStart(next)) {
        j = i + 1;
        while (isIdentPart(at(j)) || (at(j) === "." && isIdentStart(at(j + 1))))
          j++;
        return ["attr", j];
      }
      if (c === "'") {
        if (next === "\\") {
          j = i + 2;
          if (at(j) === "u" && at(j + 1) === "{") {
            while (j < n && at(j) !== "}") j++;
          }
          j++;
          return at(j) === "'" ? ["char", j + 1] : ["", i + 1];
        }
        if (next !== "'" && next !== "\n" && i + 2 < n && at(i + 2) === "'")
          return ["char", i + 3];
        if (isIdentStart(next)) return ["typevar", nameEnd(i + 1)];
        return ["", i + 1];
      }
      return ["", i + 1];
    }

    var out = [];
    var i = 0;
    var plain = -1;
    var inTemplate = false;
    var firstPart = false;
    var openTokens = [];
    var openAt = [];
    var openBraces = [];
    function flush(stop) {
      if (plain >= 0) {
        out.push(["", code.slice(plain, stop)]);
        plain = -1;
      }
    }
    while (i < n) {
      if (inTemplate) {
        var part = templateEnd(i, firstPart);
        out.push(["template", code.slice(i, part[0])]);
        i = part[0];
        inTemplate = false;
        if (part[1]) {
          openTokens.push(out.length);
          openAt.push(i);
          openBraces.push(0);
          out.push(["interp", code.slice(i, i + 2)]);
          i += 2;
        }
        continue;
      }
      var c = at(i);
      var depth = openBraces.length;
      if (c === "`") {
        flush(i);
        inTemplate = true;
        firstPart = true;
      } else if (depth > 0 && c === "}" && openBraces[depth - 1] === 0) {
        flush(i);
        out.push(["interp", "}"]);
        openTokens.pop();
        openAt.pop();
        openBraces.pop();
        i++;
        inTemplate = true;
        firstPart = false;
      } else {
        var found = scan(i);
        if (depth > 0 && c === "{") openBraces[depth - 1]++;
        else if (depth > 0 && c === "}") openBraces[depth - 1]--;
        if (found[0] === "") {
          if (plain < 0) plain = i;
        } else {
          flush(i);
          out.push([found[0], code.slice(i, found[1])]);
        }
        i = found[1];
      }
    }
    if (openTokens.length > 0) {
      out = out.slice(0, openTokens[0]);
      out.push(["template", code.slice(openAt[0])]);
    } else {
      flush(n);
    }
    return out;
  }

  // Writes the text of an editor, coloured, under it. Only text nodes and
  // spans with a class are made: nothing is written as HTML.
  function paint(area) {
    var layer = area.parentNode;
    var view = layer ? layer.querySelector("pre.run-view code") : null;
    if (!view) return;
    var path = area.getAttribute("data-path") || "";
    var parts = /\.hex$/.test(path) ? tokens(area.value) : [["", area.value]];
    var fresh = document.createDocumentFragment();
    for (var i = 0; i < parts.length; i++) {
      if (parts[i][0] === "") {
        fresh.appendChild(document.createTextNode(parts[i][1]));
      } else {
        var span = document.createElement("span");
        span.className = "tok-" + parts[i][0];
        span.textContent = parts[i][1];
        fresh.appendChild(span);
      }
    }
    // A last line that is empty still has its height.
    fresh.appendChild(document.createTextNode("\n"));
    view.textContent = "";
    view.appendChild(fresh);
    number(area);
  }

  // The numbers at the left of an editor, one for each line of its text.
  function number(area) {
    var edit = area.parentNode ? area.parentNode.parentNode : null;
    var lines = edit ? edit.querySelector(".run-lines") : null;
    if (!lines) return;
    var count = area.value.split("\n").length;
    // The empty line after a last line break is not a line.
    if (count > 1 && /\n$/.test(area.value)) count--;
    if (lines.getAttribute("data-count") === String(count)) return;
    var text = [];
    for (var i = 1; i <= count; i++) text.push(i);
    lines.textContent = text.join("\n");
    lines.setAttribute("data-count", String(count));
  }

  // With the script the editor is over the coloured code.
  var figures = document.querySelectorAll("figure.run");
  for (var f = 0; f < figures.length; f++) {
    figures[f].classList.add("live");
  }

  document.addEventListener("input", function (event) {
    var area = event.target;
    if (area && area.classList && area.classList.contains("run-code")) {
      paint(area);
    }
  });

  // The playground: a list of programs to start from, and a link that holds
  // the program. The program is after the `#`, which no server is sent.
  var tools = document.querySelector(".play-tools");
  var playArea = document.querySelector(".play textarea.run-code");
  if (tools && playArea) {
    var chosen = tools.querySelector("select");
    var share = tools.querySelector("button.share");
    var set = function (code) {
      playArea.value = code;
      paint(playArea);
    };
    var fromLink = function () {
      var found = /^#code=([A-Za-z0-9_-]+)$/.exec(location.hash);
      if (!found) return;
      try {
        var raw = atob(found[1].replace(/-/g, "+").replace(/_/g, "/"));
        var bytes = new Uint8Array(raw.length);
        for (var i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
        set(new TextDecoder("utf-8", { fatal: true }).decode(bytes));
      } catch (e) {
        // A link that was cut: the page keeps the program it has.
      }
    };
    chosen.addEventListener("change", function () {
      var samples = document.querySelectorAll("textarea.play-sample");
      if (samples[chosen.selectedIndex]) set(samples[chosen.selectedIndex].value);
    });
    share.addEventListener("click", function () {
      var bytes = new TextEncoder().encode(playArea.value);
      var raw = "";
      for (var i = 0; i < bytes.length; i++) raw += String.fromCharCode(bytes[i]);
      var hash =
        "#code=" +
        btoa(raw).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
      history.replaceState(null, "", hash);
      var done = function (word) {
        share.textContent = word;
        setTimeout(function () {
          share.textContent = "Share";
        }, 2000);
      };
      if (!navigator.clipboard) return done("The link is in the address bar");
      navigator.clipboard.writeText(location.href).then(
        function () {
          done("Link copied");
        },
        function () {
          done("The link is in the address bar");
        }
      );
    });
    window.addEventListener("hashchange", fromLink);
    tools.hidden = false;
    fromLink();
  }

  function groupOf(figure) {
    return figure.getAttribute("data-group") || "";
  }

  function filesOf(figure) {
    var group = groupOf(figure);
    var nodes = group
      ? document.querySelectorAll('textarea[data-group="' + group + '"]')
      : figure.querySelectorAll("textarea");
    var paths = [];
    var text = {};
    for (var i = 0; i < nodes.length; i++) {
      var path = nodes[i].getAttribute("data-path") || "program.hex";
      if (!Object.prototype.hasOwnProperty.call(text, path)) paths.push(path);
      text[path] = nodes[i].value;
    }
    var files = [];
    for (var j = 0; j < paths.length; j++) {
      files.push({ path: paths[j], text: text[paths[j]] });
    }
    return files;
  }

  function show(figure, value) {
    var out = figure.querySelector(".run-out");
    if (!out) return;
    out.hidden = false;
    out.textContent = value;
  }

  function finish(button) {
    button.disabled = false;
    button.textContent = "Run";
  }

  document.addEventListener("click", function (event) {
    var button = event.target && event.target.closest
      ? event.target.closest("button.run")
      : null;
    if (!button) return;
    var figure = button.closest("figure.run");
    if (!figure) return;
    event.preventDefault();
    button.disabled = true;
    button.textContent = "Running…";
    var mode = figure.getAttribute("data-mode") || "run";
    fetch(runUrl, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ mode: mode, files: filesOf(figure) }),
    })
      .then(function (response) {
        if (response.status === 429) {
          return {
            body: {
              stderr:
                "You ran many programs in a short time. Wait a minute, then press Run again.",
            },
          };
        }
        return response.json().then(function (body) {
          return { ok: response.ok, body: body };
        });
      })
      .then(function (result) {
        var body = result.body || {};
        var text = "";
        if (body.stdout) text += body.stdout;
        if (body.stderr) {
          if (text && text.charAt(text.length - 1) !== "\n") text += "\n";
          text += body.stderr;
        }
        if (!text) {
          text =
            body.status === "ran"
              ? "The program ran. It prints nothing."
              : body.status || "no output";
        }
        show(figure, text);
        finish(button);
      })
      .catch(function () {
        show(
          figure,
          "Run does not answer now. Try again later, or build the program on your machine.",
        );
        finish(button);
      });
  });
})();
