const VM_ENGINE_KEY = 'oxiwarp:vmEngine';

let wasmBindgen = null;
let wasmInitializing = false;
let wasmReady = false;

async function ensureWasmLoaded() {
    if (wasmReady) return true;
    if (wasmInitializing) {
        while (wasmInitializing) {
            await new Promise(r => setTimeout(r, 50));
        }
        return wasmReady;
    }
    wasmInitializing = true;
    try {
        let bindgen = window.wasm_bindgen;
        let needsExplicitWasmPath = false;

        if (!bindgen) {
            await new Promise((resolve, reject) => {
                const script = document.createElement('script');
                script.src = 'static/wasm/oxiwarp_vm.js';
                script.onload = resolve;
                script.onerror = () => reject(new Error('Failed to load WASM script'));
                document.head.appendChild(script);
            });

            bindgen = window.wasm_bindgen;
        }

        if (!bindgen) {
            try {
                bindgen = (0, eval)('wasm_bindgen');
            } catch (evalErr) {
                // indirect eval failed
            }
        }

        if (!bindgen) {
            try {
                const response = await fetch('static/wasm/oxiwarp_vm.js');
                const scriptText = await response.text();
                const modifiedText = scriptText + '\nwindow.wasm_bindgen = wasm_bindgen;';
                const inlineScript = document.createElement('script');
                inlineScript.textContent = modifiedText;
                document.head.appendChild(inlineScript);
                bindgen = window.wasm_bindgen;
                needsExplicitWasmPath = true;
            } catch (fetchErr) {
                // fetch approach also failed
            }
        }

        if (!bindgen) {
            throw new Error('wasm_bindgen global not found after script load');
        }

        if (needsExplicitWasmPath) {
            await bindgen('static/wasm/oxiwarp_vm_bg.wasm');
        } else {
            await bindgen();
        }

        wasmBindgen = bindgen;
        wasmReady = true;
        console.log('[OxiWarp] WASM module loaded successfully');
        return true;
    } catch (e) {
        console.error('[OxiWarp] WASM loading failed:', e);
        wasmReady = false;
        return false;
    } finally {
        wasmInitializing = false;
    }
}

export function getVmEnginePreference() {
    try {
        return localStorage.getItem(VM_ENGINE_KEY) || 'oxiwarp';
    } catch {
        return 'oxiwarp';
    }
}

export function setVmEnginePreference(engine) {
    try {
        localStorage.setItem(VM_ENGINE_KEY, engine);
    } catch {
        // ignore
    }
}

export function isOxiwarpEngine() {
    return getVmEnginePreference() === 'oxiwarp';
}

export async function createRustRuntime() {
    const loaded = await ensureWasmLoaded();
    if (!loaded || !wasmBindgen) {
        throw new Error('WASM module not available');
    }

    const JsRuntime = wasmBindgen.JsRuntime;
    if (!JsRuntime) {
        throw new Error('JsRuntime not found in wasm_bindgen exports');
    }

    const runtime = new JsRuntime();
    return runtime;
}

export function isWasmReady() {
    return wasmReady;
}
