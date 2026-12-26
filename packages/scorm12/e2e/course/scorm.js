// Finds the API the way published courses do: up the parents, then the opener.
function findApi(start) {
  let current = start;
  for (let depth = 0; depth < 10; depth += 1) {
    if (current.API) return current.API;
    if (current.parent === current) break;
    current = current.parent;
  }
  return start.opener ? findApi(start.opener) : null;
}

const API = findApi(window);
