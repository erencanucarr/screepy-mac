(() => {
  const index = window.SCREEPY_INDEX || [];
  const input = document.getElementById("q");
  const hits = document.getElementById("hits");
  const side = document.getElementById("side");
  const toggle = side.querySelector(".side-toggle");
  let active = -1;

  const escape = (text) => text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

  const rank = (entry, words) => {
    const title = entry[0].toLowerCase();
    const rest = `${entry[2]} ${entry[3]}`.toLowerCase();
    let score = 0;
    for (const word of words) {
      if (title.startsWith(word)) score += 6;
      else if (title.includes(word)) score += 4;
      else if (rest.includes(word)) score += 1;
      else return 0;
    }
    if (entry[2] === "Guide") score += 2;
    return score;
  };

  const close = () => {
    hits.hidden = true;
    hits.innerHTML = "";
    active = -1;
    input.setAttribute("aria-expanded", "false");
  };

  const mark = (next) => {
    const links = hits.querySelectorAll("a");
    if (!links.length) return;
    active = (next + links.length) % links.length;
    links.forEach((a, i) => a.classList.toggle("on", i === active));
    links[active].scrollIntoView({ block: "nearest" });
  };

  const search = () => {
    const words = input.value.toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return close();
    const found = index
      .map((entry) => [rank(entry, words), entry])
      .filter(([score]) => score > 0)
      .sort((a, b) => b[0] - a[0])
      .slice(0, 12);
    hits.innerHTML = found.length
      ? found.map(([, e]) => `<a href="${escape(e[1])}"><b>${escape(e[0])}</b><small>${escape(e[2])}${e[3] ? ` · ${escape(e[3])}` : ""}</small></a>`).join("")
      : `<p>No results for “${escape(input.value)}”</p>`;
    hits.hidden = false;
    input.setAttribute("aria-expanded", "true");
    active = -1;
    if (found.length) mark(0);
  };

  input.setAttribute("role", "combobox");
  input.setAttribute("aria-controls", "hits");
  input.setAttribute("aria-expanded", "false");
  input.addEventListener("input", search);
  input.addEventListener("focus", search);
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      mark(active + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      mark(active - 1);
    } else if (e.key === "Enter") {
      const link = hits.querySelectorAll("a")[active];
      if (link) {
        e.preventDefault();
        link.click();
      }
    } else if (e.key === "Escape") {
      input.value = "";
      close();
      input.blur();
    }
  });
  hits.addEventListener("click", (e) => {
    if (e.target.closest("a")) {
      input.value = "";
      close();
    }
  });
  document.addEventListener("click", (e) => {
    if (!e.target.closest(".search")) close();
  });
  document.addEventListener("keydown", (e) => {
    const typing = /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement.tagName);
    if (e.key === "/" && !typing && !e.metaKey && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      input.focus();
      input.select();
    }
  });

  const preset = new URLSearchParams(location.search).get("q");
  if (preset) {
    input.value = preset;
    search();
  }

  toggle.addEventListener("click", () => {
    const open = !side.classList.contains("open");
    side.classList.toggle("open", open);
    toggle.setAttribute("aria-expanded", String(open));
  });

  const openTarget = () => {
    const id = decodeURIComponent(location.hash.slice(1));
    const target = id && document.getElementById(id);
    if (!target) return;
    const fold = target.closest("details");
    if (fold && !fold.open) {
      fold.open = true;
      target.scrollIntoView();
    }
  };
  window.addEventListener("hashchange", openTarget);
  openTarget();

  const tocLinks = [...document.querySelectorAll(".toc a")];
  if (tocLinks.length && "IntersectionObserver" in window) {
    const byId = new Map(tocLinks.map((a) => [a.getAttribute("href").slice(1), a]));
    const visible = new Set();
    const spy = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) visible.add(entry.target.id);
        else visible.delete(entry.target.id);
      }
      const first = tocLinks.find((a) => visible.has(a.getAttribute("href").slice(1)));
      if (first) tocLinks.forEach((a) => a.classList.toggle("on", a === first));
    }, { rootMargin: "-80px 0px -60% 0px" });
    byId.forEach((_, id) => {
      const el = document.getElementById(id);
      if (el) spy.observe(el);
    });
  }
})();
