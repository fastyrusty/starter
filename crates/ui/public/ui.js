// FastyRusty UI kit: small progressive enhancement. Pages work without it.
(function () {
  "use strict";
  var csrf = function () {
    var m = document.querySelector('meta[name="csrf-token"]');
    return m ? m.content : "";
  };

  // Confirm destructive submits: <form data-confirm="Delete?">
  document.addEventListener("submit", function (e) {
    var form = e.target;
    var msg = form.getAttribute("data-confirm");
    if (msg && !window.confirm(msg)) e.preventDefault();
  });

  // Bulk selection: <input type="checkbox" data-select-all="ids[]">
  document.addEventListener("change", function (e) {
    var name = e.target.getAttribute && e.target.getAttribute("data-select-all");
    if (!name) return;
    document.querySelectorAll('input[type="checkbox"][name="' + name + '"]').forEach(function (box) {
      box.checked = e.target.checked;
    });
  });

  // Slug autofill: <input data-slug-from="title">
  document.querySelectorAll("[data-slug-from]").forEach(function (slug) {
    var source = slug.form && slug.form.elements[slug.getAttribute("data-slug-from")];
    if (!source) return;
    var touched = slug.value !== "";
    slug.addEventListener("input", function () { touched = slug.value !== ""; });
    source.addEventListener("input", function () {
      if (touched) return;
      slug.value = source.value.toLowerCase().normalize("NFKD").replace(/[\u0300-\u036f]/g, "")
        .replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
    });
  });

  // Repeatable rows (content type field builder): <template data-repeat="fields"> + <button data-repeat-add="fields">
  document.addEventListener("click", function (e) {
    var add = e.target.closest && e.target.closest("[data-repeat-add]");
    if (add) {
      var key = add.getAttribute("data-repeat-add");
      var tpl = document.querySelector('template[data-repeat="' + key + '"]');
      var list = document.querySelector('[data-repeat-list="' + key + '"]');
      if (!tpl || !list) return;
      var index = list.children.length;
      while (list.querySelector('[data-index="' + index + '"]')) index++;
      var html = tpl.innerHTML.replace(/__INDEX__/g, String(index));
      list.insertAdjacentHTML("beforeend", html);
      return;
    }
    var remove = e.target.closest && e.target.closest("[data-repeat-remove]");
    if (remove) {
      var row = remove.closest("[data-index]");
      if (row) row.remove();
    }
  });

  // Theme toggle: <button data-theme-toggle>
  var root = document.documentElement;
  var saved = null;
  try { saved = localStorage.getItem("theme"); } catch (_) {}
  if (saved) root.setAttribute("data-theme", saved);
  document.addEventListener("click", function (e) {
    if (!e.target.closest || !e.target.closest("[data-theme-toggle]")) return;
    var dark = root.getAttribute("data-theme") === "dark" ||
      (!root.getAttribute("data-theme") && window.matchMedia("(prefers-color-scheme: dark)").matches);
    var next = dark ? "light" : "dark";
    root.setAttribute("data-theme", next);
    try { localStorage.setItem("theme", next); } catch (_) {}
  });

  // Kanban drag and drop: <div data-kanban data-move-url="/app/tasks/move">
  //   lists: [data-kanban-list][data-column="ID"], cards: [data-kanban-card][data-id="ID"] draggable
  document.querySelectorAll("[data-kanban]").forEach(function (board) {
    var url = board.getAttribute("data-move-url");
    var dragged = null;
    board.addEventListener("dragstart", function (e) {
      var card = e.target.closest("[data-kanban-card]");
      if (!card) return;
      dragged = card;
      card.classList.add("is-dragging");
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", card.getAttribute("data-id"));
    });
    board.addEventListener("dragend", function () {
      if (dragged) dragged.classList.remove("is-dragging");
      board.querySelectorAll(".is-over").forEach(function (el) { el.classList.remove("is-over"); });
      dragged = null;
    });
    board.addEventListener("dragover", function (e) {
      var list = e.target.closest("[data-kanban-list]");
      if (!list || !dragged) return;
      e.preventDefault();
      list.classList.add("is-over");
      var after = null;
      list.querySelectorAll("[data-kanban-card]:not(.is-dragging)").forEach(function (card) {
        var box = card.getBoundingClientRect();
        if (after === null && e.clientY < box.top + box.height / 2) after = card;
      });
      if (after) list.insertBefore(dragged, after); else list.appendChild(dragged);
    });
    board.addEventListener("dragleave", function (e) {
      var list = e.target.closest("[data-kanban-list]");
      if (list && !list.contains(e.relatedTarget)) list.classList.remove("is-over");
    });
    board.addEventListener("drop", function (e) {
      var list = e.target.closest("[data-kanban-list]");
      if (!list || !dragged) return;
      e.preventDefault();
      list.classList.remove("is-over");
      var cards = Array.prototype.slice.call(list.querySelectorAll("[data-kanban-card]"));
      var body = {
        task: dragged.getAttribute("data-id"),
        column: list.getAttribute("data-column"),
        position: cards.indexOf(dragged)
      };
      board.querySelectorAll("[data-kanban-list]").forEach(function (l) {
        var count = l.parentElement.querySelector("[data-kanban-count]");
        if (count) count.textContent = l.querySelectorAll("[data-kanban-card]").length;
      });
      if (!url) return;
      fetch(url, {
        method: "POST",
        credentials: "same-origin",
        headers: { "Content-Type": "application/json", "Accept": "application/json", "X-CSRF-TOKEN": csrf() },
        body: JSON.stringify(body)
      }).then(function (res) {
        if (!res.ok) window.location.reload();
      }).catch(function () { window.location.reload(); });
    });
  });
})();
