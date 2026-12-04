// Runs before first paint (not deferred): the saved theme, else the system preference, as
// data-theme on <html> (the UI8Kit theme reads data-theme="dark" or the .dark class).
(function () {
  var t = null;
  try { t = localStorage.getItem("theme"); } catch (_) {}
  if (t !== "dark" && t !== "light") t = window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  document.documentElement.setAttribute("data-theme", t);
  if (t === "dark") document.documentElement.classList.add("dark");
})();
