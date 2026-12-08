// Landing-page tabs for the install methods.
(function () {
  function activate(root, name) {
    root.querySelectorAll("[data-pe-tab]").forEach(function (button) {
      button.classList.toggle("is-active", button.dataset.peTab === name);
    });
    root.querySelectorAll("[data-pe-panel]").forEach(function (panel) {
      panel.classList.toggle("is-active", panel.dataset.pePanel === name);
    });
  }

  function initTabs() {
    document.querySelectorAll("[data-pe-tabs]").forEach(function (root) {
      var buttons = root.querySelectorAll("[data-pe-tab]");
      if (!buttons.length) return;
      buttons.forEach(function (button) {
        button.addEventListener("click", function () {
          activate(root, button.dataset.peTab);
        });
      });
      activate(root, buttons[0].dataset.peTab);
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", initTabs);
  } else {
    initTabs();
  }
})();
