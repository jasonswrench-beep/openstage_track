"use strict";
(() => {
  // src/keys.ts
  var hasCommand = (event) => event.ctrlKey !== event.metaKey;
  function isWindowShortcut(event) {
    if (event.altKey) return false;
    if (event.ctrlKey || event.metaKey) return hasCommand(event) && !event.shiftKey && /^[1-5os]$/i.test(event.key);
    return event.key === "F6" || event.key === "F1" && !event.shiftKey;
  }
  function forwardShortcuts(page) {
    const pass = (event) => {
      if (event.defaultPrevented || !isWindowShortcut(event)) return;
      event.preventDefault();
      const { key, shiftKey } = event;
      const message = { type: "openstage-track:key", key, shiftKey, ctrlKey: hasCommand(event) };
      page.parent.postMessage(message, "*");
    };
    const onKey = (event) => {
      event.currentTarget?.removeEventListener("keydown", pass);
      event.currentTarget?.addEventListener("keydown", pass);
    };
    const visit = () => watch(page);
    const visitNext = () => page.setTimeout(visit);
    const watch = (target) => {
      try {
        target.addEventListener("keydown", onKey, true);
        target.addEventListener("blur", visit);
        target.addEventListener("pagehide", visitNext);
        target.document.addEventListener("load", visit, true);
      } catch {
        return;
      }
      for (let index = 0; index < target.length; index += 1) {
        const frame2 = target[index];
        if (frame2) watch(frame2);
      }
    };
    watch(page);
  }

  // src/activity.ts
  var WINDOW_CHECK = 500;
  var SILENCE = 4e3;
  function watchForSilence(launch, note2) {
    const site = new URL(launch.courseUrl).host;
    const check = async () => {
      let heard = false;
      try {
        const response = await fetch(`activity/launches/${launch.launch}/heard`);
        if (!response.ok) return;
        heard = await response.json();
      } catch {
      }
      if (heard) {
        note2.textContent = "";
        return;
      }
      if (!note2.textContent) {
        note2.textContent = `This lesson has not sent anything to Track yet. If its page does not appear below, ${site} can't be reached, or it does not let its page open here. Check your connection and the lesson's address, then play the lesson again.`;
      }
      setTimeout(() => void check(), WINDOW_CHECK);
    };
    setTimeout(() => void check(), SILENCE);
  }
  function post(url, keepalive) {
    return fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}", keepalive });
  }
  function inScenario() {
    try {
      return window.parent !== window && /\/stage$/.test(window.parent.location.pathname);
    } catch {
      return false;
    }
  }
  async function start(frame2, opener2, note2) {
    const response = await post("activity/start", false);
    if (!response.ok) throw new Error(`The server answered ${response.status}`);
    const launch = await response.json();
    document.title = launch.title;
    let closed = false;
    const close = () => {
      if (closed) return;
      closed = true;
      post(`activity/launches/${launch.launch}/closing`, true).catch(() => {
      });
    };
    window.addEventListener("pagehide", close);
    if (!launch.ownWindow || inScenario()) {
      frame2.title = launch.title;
      if (launch.outside) {
        frame2.allow += "; loopback-network";
        frame2.dataset.loading = "";
        frame2.addEventListener("load", () => delete frame2.dataset.loading, { once: true });
        watchForSilence(launch, note2);
      }
      frame2.src = launch.courseUrl;
      return;
    }
    frame2.hidden = true;
    opener2.hidden = false;
    const text = opener2.querySelector("p");
    const button = opener2.querySelector("button");
    if (!text || !button) return;
    button.addEventListener("click", () => {
      const course = window.open(launch.courseUrl, "_blank");
      if (!course) {
        text.textContent = "The window could not be opened.";
        return;
      }
      button.hidden = true;
      text.textContent = "The course is open in its own window.";
      const timer = setInterval(() => {
        if (!course.closed) return;
        clearInterval(timer);
        text.textContent = "The course's window was closed.";
        close();
      }, WINDOW_CHECK);
      window.addEventListener("pagehide", () => course.close());
    });
  }
  if (window.parent !== window) forwardShortcuts(window);
  var frame = document.querySelector("iframe");
  var opener = document.querySelector("#own-window");
  var note = document.querySelector("[role=status]");
  var problem = document.querySelector("[role=alert]");
  if (frame && opener && note && problem) {
    start(frame, opener, note).catch((error) => {
      frame.hidden = true;
      problem.hidden = false;
      problem.textContent = `The course could not be started. ${String(error)}`;
    });
  }
})();
