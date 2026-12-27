// What every page has: a Copy button on code, and a side column that shows
// the page that is open. Without this script the pages read the same.
(function () {
  "use strict";

  // The side column scrolls by itself; bring the open page into its view.
  var open = document.querySelector('.page > aside a[aria-current="page"]');
  var list = open && open.closest("ul");
  if (list && list.scrollHeight > list.clientHeight) {
    var place = open.getBoundingClientRect().top - list.getBoundingClientRect().top;
    list.scrollTop += place - list.clientHeight / 2;
  }

  if (!navigator.clipboard) return;

  function copyButton(read) {
    var button = document.createElement("button");
    button.type = "button";
    button.className = "au-btn au-btn--outline au-btn--s copy";
    button.textContent = "Copy";
    button.addEventListener("click", function () {
      navigator.clipboard.writeText(read()).then(
        function () {
          say(button, "Copied");
        },
        function () {
          say(button, "Not copied");
        }
      );
    });
    return button;
  }

  function say(button, word) {
    button.textContent = word;
    setTimeout(function () {
      button.textContent = "Copy";
    }, 1500);
  }

  // An editor: the button stands beside Run, and copies the text as edited.
  document.querySelectorAll("figure.run").forEach(function (figure) {
    var bar = figure.querySelector(".run-bar");
    var area = figure.querySelector("textarea.run-code");
    if (!bar || !area) return;
    var button = copyButton(function () {
      return area.value;
    });
    bar.insertBefore(button, bar.querySelector("button.run"));
  });

  // Commands and files: code with a language. Output has none, and no button.
  document
    .querySelectorAll('.au-prose pre > code[class^="language-"], figure.au-code > pre > code')
    .forEach(function (code) {
      var pre = code.parentNode;
      var box = document.createElement("div");
      box.className = "copy-box";
      pre.parentNode.insertBefore(box, pre);
      box.appendChild(pre);
      box.appendChild(
        copyButton(function () {
          return code.textContent.replace(/\n$/, "");
        })
      );
    });
})();
