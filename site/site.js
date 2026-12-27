"use strict";

const key = "sentinel.theme";
const preference = matchMedia("(prefers-color-scheme: dark)");
const root = document.documentElement;
const screenshots = "[data-zoom], .choices a";
const safeMode = value => ["dark", "light"].includes(value) ? value : "system";
let mode = "system";
try {
  mode = safeMode(localStorage.getItem(key));
} catch {
  // A blocked storage area should not disable theming for this page.
}

function applyTheme() {
  const dark = mode === "dark" || (mode === "system" && preference.matches);
  root.dataset.theme = dark ? "dark" : "light";
  const picker = document.getElementById("theme");
  if (picker) picker.value = mode;
  for (const link of document.querySelectorAll(screenshots)) {
    link.href = link.href.replace(/(?:-dark)?\.png(?=\?|$)/, dark ? "-dark.png" : ".png");
    const image = link.querySelector("img");
    if (image && image.src !== link.href) image.src = link.href;
  }
}

// Resolve the palette before loading the stylesheet, even on a deep link.
applyTheme();
document.addEventListener("DOMContentLoaded", () => {
  const picker = document.getElementById("theme");
  document.getElementById("appearance").hidden = false;
  picker.addEventListener("change", () => {
    mode = safeMode(picker.value);
    applyTheme();
    try {
      if (mode === "system") localStorage.removeItem(key);
      else localStorage.setItem(key, mode);
    } catch {
      // The visible selection still works until the user navigates away.
    }
  });
  applyTheme();
  preference.addEventListener("change", applyTheme);
  window.addEventListener("storage", event => {
    if (event.key === key || event.key === null) {
      mode = safeMode(event.newValue);
      applyTheme();
    }
  });
  window.addEventListener("pageshow", event => {
    if (!event.persisted) return;
    try {
      mode = safeMode(localStorage.getItem(key));
    } catch { /* Retain the current page preference. */ }
    applyTheme();
  });

  const views = document.querySelectorAll("details[data-view]");
  const screenImage = document.getElementById("screen");
  const zoom = document.getElementById("zoom");
  const descriptions = {
    bilan: "Accueil de Sentinel avec le bouton Lancer le bilan et les raccourcis.",
    disque: "Carte des dossiers et espace occupé par volume dans Sentinel.",
    "mises-a-jour": "Sélection et état des mises à jour proposées par Sentinel.",
    profils: "Options des profils de performances et de restauration des réglages.",
  };
  const viewer = document.getElementById("viewer");
  if (viewer?.showModal) {
    for (const link of document.querySelectorAll(screenshots)) {
      link.addEventListener("click", event => {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
        const image = viewer.querySelector("img");
        image.src = link.href;
        image.alt = link.querySelector("img")?.alt ?? descriptions[link.closest("details").dataset.view];
        document.getElementById("original").href = link.href;
        viewer.showModal();
        event.preventDefault();
      });
    }
    viewer.querySelector("button").addEventListener("click", () => viewer.close());
    viewer.addEventListener("click", event => {
      if (event.target === viewer) viewer.close();
    });
  }
  for (const view of views) {
    view.addEventListener("toggle", () => {
      if (!view.open) return;
      for (const other of views) {
        if (other !== view) other.open = false;
      }
      screenImage.src = view.querySelector("a").href;
      screenImage.alt = descriptions[view.dataset.view];
      zoom.href = screenImage.src;
    });
  }
});
