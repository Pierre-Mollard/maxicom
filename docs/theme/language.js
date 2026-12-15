// A button in the menu bar to the same page in the other language: the French guide is
// built in fr/, with the English one's page names and section ids (tools/docs/guide.py)
(() => {
    const buttons = document.querySelector("#mdbook-menu-bar .right-buttons, .menu-bar .right-buttons");
    if (!buttons) {
        return;
    }
    const french = document.documentElement.lang === "fr";
    const link = document.createElement("a");
    const page = () => {
        const name = window.location.pathname.split("/").pop() || "index.html";
        return path_to_root + (french ? "../" : "fr/") + name + window.location.hash;
    };
    link.href = page();
    // the section in view when clicked, not when the page opened
    link.addEventListener("click", () => {
        link.href = page();
    });
    link.lang = french ? "en" : "fr";
    link.hreflang = link.lang;
    link.title = french ? "Read this page in English" : "Lire cette page en français";
    link.setAttribute("aria-label", link.title);
    link.className = "language-button";
    link.textContent = french ? "English" : "Français";
    buttons.prepend(link);
})();
