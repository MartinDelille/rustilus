// Shows what happens until the game draws its first images. Trunk calls these
// functions while it loads the program. `hide_loading_screen` in `src/main.rs`
// removes the screen.

const MEGABYTE = 1e6;

export default function loadingScreen() {
  const screen = document.getElementById("loading");
  const step = document.getElementById("loading-step");
  const detail = document.getElementById("loading-detail");
  const bar = document.getElementById("loading-bar");

  function fail(error) {
    // The game removes the screen when it runs.
    if (!screen.isConnected) return;
    screen.className = "failed";
    step.textContent = "The game could not start";
    detail.textContent = `Reload the page, or try another browser. (${error?.message ?? error})`;
  }

  window.addEventListener("error", (event) => fail(event.error ?? event.message));
  window.addEventListener("unhandledrejection", (event) => fail(event.reason));

  return {
    onProgress({ current, total }) {
      if (current < total) {
        const loaded = (current / MEGABYTE).toFixed(0);
        detail.textContent = `${loaded} of ${(total / MEGABYTE).toFixed(0)} MB`;
        bar.style.transform = `scaleX(${current / total})`;
      } else {
        screen.className = "starting";
        step.textContent = "Starting the game";
        detail.textContent = "The browser prepares the program";
        bar.style.transform = "";
      }
    },
    onSuccess() {
      step.textContent = "Drawing the sea";
      detail.textContent = "The first images can take some time";
    },
    onFailure: fail,
  };
}
