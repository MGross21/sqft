const name = location.search.slice(1);
const load = (path) => {
  importScripts(`${path}.js`);
  return `${path}_bg.wasm`;
};

let wasm;
try {
  if (name !== "vision" || !crossOriginIsolated) throw null;
  wasm = load("threads/vision");
} catch {
  wasm = load(name);
}

if (self.name === "helper") {
  onmessage = async ({ data: [module_or_path, memory] }) => {
    await wasm_bindgen({ module_or_path, memory });
    wasm_bindgen.help();
  };
} else {
  // A failed promise stays inside the worker; an error reaches the page.
  wasm_bindgen({ module_or_path: wasm }).catch((e) => setTimeout(() => { throw e; }));
}
