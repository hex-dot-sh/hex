// Run on the documentation (D343).
//
// Each figure.example.run is a program. Its button sends the text of the
// editors in its group to POST /run and writes the output under the button.
// Without this script the program is still on the page. Nothing is written
// with HTML: the output is textContent.
(function () {
  "use strict";

  if (!window.fetch) return;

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
    fetch("/run", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ mode: mode, files: filesOf(figure) }),
    })
      .then(function (response) {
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
        if (!text) text = body.status || "no output";
        show(figure, text);
        finish(button);
      })
      .catch(function () {
        show(
          figure,
          "Could not run the program. The site has to be served for Run to answer.",
        );
        finish(button);
      });
  });
})();
