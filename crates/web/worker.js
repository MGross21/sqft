const name = location.search.slice(1);
importScripts(`${name}.js`);
wasm_bindgen({ module_or_path: `${name}_bg.wasm` });
