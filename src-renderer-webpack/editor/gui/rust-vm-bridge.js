import {isOxiwarpEngine, createRustRuntime} from './rust-vm-adapter.js';

class RustVmBridge {
    constructor(jsVM) {
        this.jsVM = jsVM;
        this.rustRuntime = null;
        this.initialized = false;
        this.running = false;
        this.projectLoaded = false;
        this.originalRuntimeStep = null;
        this.originalRuntimeStart = null;
        this.originalRuntimeStop = null;
        this.originalLoadProject = null;
        this._stepInProgress = false;
    }

    static isOxiwarpEngine() {
        return isOxiwarpEngine();
    }

    async init() {
        if (this.initialized) return true;
        try {
            this.rustRuntime = await createRustRuntime();
            this.initialized = true;
            console.log('[OxiWarp] Rust VM bridge initialized');
            return true;
        } catch (e) {
            console.error('[OxiWarp] Rust VM bridge init failed:', e);
            this.initialized = false;
            return false;
        }
    }

    async loadProject(data) {
        if (!this.rustRuntime) return;
        try {
            const uint8 = new Uint8Array(data);
            this.rustRuntime.load_project(uint8);
            this.projectLoaded = true;
            console.log('[OxiWarp] Project loaded into Rust VM');
        } catch (e) {
            console.error('[OxiWarp] Failed to load project:', e);
            this.projectLoaded = false;
        }
    }

    installRuntimeHooks() {
        const runtime = this.jsVM.runtime;
        if (!runtime) {
            console.error('[OxiWarp] JS VM runtime not found');
            return;
        }

        this.originalRuntimeStep = runtime._step.bind(runtime);
        this.originalRuntimeStart = runtime.start.bind(runtime);
        this.originalStartHats = runtime.startHats.bind(runtime);

        const self = this;

        runtime._step = function () {
            if (!self.rustRuntime || !self.projectLoaded) {
                return self.originalRuntimeStep();
            }
            return self.rustStep();
        };

        runtime.startHats = function (requestedHatOpcode, optMatchFields, optTarget) {
            if (self.rustRuntime && self.projectLoaded && self.running) {
                if (requestedHatOpcode === 'event_whenthisspriteclicked' && optTarget) {
                    const targetName = optTarget.sprite ? optTarget.sprite.name : null;
                    if (targetName) {
                        const entityNames = self.rustRuntime.entity_names();
                        const idx = entityNames.indexOf(targetName);
                        if (idx >= 0) {
                            self.rustRuntime.on_sprite_clicked(idx);
                        }
                    }
                    return [];
                }
                if (requestedHatOpcode === 'event_whenstageclicked') {
                    return [];
                }
                if (requestedHatOpcode === 'event_whenkeypressed' && optMatchFields) {
                    const key = optMatchFields.KEY_OPTION;
                    if (key) {
                        self.rustRuntime.post_io_data("keyboard", {
                            key: key,
                            isDown: true
                        });
                    }
                    return [];
                }
            }
            return self.originalStartHats(requestedHatOpcode, optMatchFields, optTarget);
        };

        const originalGreenFlag = self.jsVM.greenFlag.bind(self.jsVM);
        self.jsVM.greenFlag = function () {
            if (self.rustRuntime && self.projectLoaded) {
                self.rustGreenFlag();
            } else {
                originalGreenFlag();
            }
        };

        const originalStopAll = self.jsVM.stopAll.bind(self.jsVM);
        self.jsVM.stopAll = function () {
            if (self.rustRuntime && self.running) {
                self.rustStopAll();
            }
            originalStopAll();
        };

        console.log('[OxiWarp] Runtime hooks installed - OxiWarp-VM engine active');
        console.log('%c[OxiWarp-VM] 已激活 - Rust WASM VM 正在运行', 'background: #4CAF50; color: white; font-size: 14px; padding: 4px 8px; border-radius: 4px;');

        window.__OXIWARP_VM_ACTIVE__ = true;
        window.__OXIWARP_VM_VERSION__ = '0.1.0';

        this.jsVM.runtime.on('PROJECT_LOADED', function () {
            console.log('[OxiWarp] PROJECT_LOADED event detected');
        });

        this.originalLoadProject = this.jsVM.loadProject.bind(this.jsVM);
        const savedOriginalLoadProject = this.originalLoadProject;
        this.jsVM.loadProject = async function (input) {
            await savedOriginalLoadProject(input);

            if (self.rustRuntime && self.initialized) {
                try {
                    const sb3Data = await self.jsVM.saveProjectSb3('arraybuffer');
                    if (sb3Data) {
                        const uint8 = new Uint8Array(sb3Data);
                        self.rustRuntime.load_project(uint8);
                        self.projectLoaded = true;
                        console.log('[OxiWarp] Project reloaded into Rust VM after loadProject');
                    }
                } catch (e) {
                    console.error('[OxiWarp] Failed to reload project into Rust VM:', e);
                }
            }
        };
    }

    rustGreenFlag() {
        if (!this.rustRuntime) {
            console.warn('[OxiWarp] rustGreenFlag called but no rustRuntime');
            return;
        }

        console.log('[OxiWarp] rustGreenFlag called, projectLoaded:', this.projectLoaded, 'initialized:', this.initialized);

        try {
            this.jsVM.runtime.stopAll();
        } catch (e) {}

        try {
            this.jsVM.runtime.emit('PROJECT_START');
        } catch (e) {}

        try {
            if (this.jsVM.runtime.ioDevices && this.jsVM.runtime.ioDevices.clock) {
                this.jsVM.runtime.ioDevices.clock.resetProjectTimer();
            }
        } catch (e) {}

        try {
            const targets = this.jsVM.runtime.targets;
            if (targets) {
                for (let i = 0; i < targets.length; i++) {
                    const target = targets[i];
                    if (!target) continue;
                    if (typeof target.clearEdgeActivatedValues === 'function') {
                        target.clearEdgeActivatedValues();
                    }
                    if (typeof target.onGreenFlag === 'function') {
                        target.onGreenFlag();
                    }
                }
            }
        } catch (e) {}

        this.rustRuntime.start();
        this.running = true;

        console.log('[OxiWarp] After start - debug:', this.rustRuntime.debugInfo());
        console.log('[OxiWarp] Variables dump:\n' + this.rustRuntime.dumpVariables());

        try {
            if (!this.jsVM.runtime.frameLoop || !this.jsVM.runtime.frameLoop.running) {
                this.jsVM.runtime.start();
            }
        } catch (e) {}

        try {
            this.jsVM.runtime.emit('PROJECT_RUN_START');
        } catch (e) {}

        console.log('[OxiWarp] Green flag - Rust VM executing');
    }

    rustStopAll() {
        if (!this.rustRuntime) return;

        this.rustRuntime.stop_all();
        this.running = false;

        try {
            this.jsVM.runtime.emit('PROJECT_STOP_ALL');
        } catch (e) {}

        try {
            this.jsVM.runtime.emit('PROJECT_RUN_STOP');
        } catch (e) {}

        console.log('[OxiWarp] Stop all - Rust VM stopped');
    }

    rustStep() {
        if (!this.rustRuntime) {
            return this.originalRuntimeStep();
        }

        if (!this.running || !this.projectLoaded) {
            return this.originalRuntimeStep();
        }

        try {
            try {
                this.jsVM.runtime.emit('BEFORE_EXECUTE');
            } catch (e) {}

            this.syncIOData();

            const hasThreads = this.rustRuntime.step();

            if (!this._stepCount) this._stepCount = 0;
            this._stepCount++;
            if (this._stepCount <= 5 || this._stepCount % 60 === 0) {
                console.log('[OxiWarp] Step', this._stepCount, 'hasThreads:', hasThreads,
                    'debug:', this.rustRuntime.debugInfo());
            }

            this.syncState();

            try {
                this.jsVM.runtime.emit('AFTER_EXECUTE');
            } catch (e) {}

            try {
                if (typeof this.jsVM.runtime._emitProjectRunStatus === 'function') {
                    this.jsVM.runtime._emitProjectRunStatus(hasThreads ? 1 : 0);
                } else {
                    if (hasThreads) {
                        this.jsVM.runtime.emit('PROJECT_RUN_START');
                    } else {
                        this.jsVM.runtime.emit('PROJECT_RUN_STOP');
                    }
                }
            } catch (e) {}

            try {
                if (this.jsVM.runtime._refreshTargets) {
                    this.jsVM.runtime.emit('TARGETS_UPDATE', false);
                    this.jsVM.runtime._refreshTargets = false;
                }
            } catch (e) {}

            try {
                if (this.jsVM.runtime._monitorState && this.jsVM.runtime._monitorState.dirty) {
                    this.jsVM.runtime.emit('MONITORS_UPDATE', this.jsVM.runtime._monitorState.shallowClone());
                    this.jsVM.runtime._monitorState.dirty = false;
                }
            } catch (e) {}

            if (!hasThreads) {
                this.running = false;
            }

            return hasThreads;
        } catch (e) {
            console.error('[OxiWarp] Step error, falling back to JS VM:', e);
            this.running = false;
            return this.originalRuntimeStep();
        }
    }

    syncIOData() {
        if (!this.rustRuntime || !this.jsVM || !this.jsVM.runtime) return;
        try {
            const io = this.jsVM.runtime.ioDevices;
            if (io) {
                if (io.mouse) {
                    const mouse = io.mouse;
                    const isDown = mouse.getIsDown ? mouse.getIsDown() : !!mouse._isDown;
                    const wasDown = !!this._lastMouseDown;
                    const scratchX = mouse.getScratchX ? mouse.getScratchX() : (mouse._scratchX || 0);
                    const scratchY = mouse.getScratchY ? mouse.getScratchY() : (mouse._scratchY || 0);

                    this.rustRuntime.post_io_data("mouse", {
                        x: scratchX,
                        y: scratchY,
                        isDown: isDown
                    });

                    this._lastMouseDown = isDown;
                }
                if (io.keyboard) {
                    const keyboard = io.keyboard;
                    if (keyboard._keysPressed) {
                        this.rustRuntime.post_io_data("keyboard_all", {
                            keys: keyboard._keysPressed.slice()
                        });
                    }
                }
            }
        } catch (e) {
            // ignore
        }
    }

    syncState() {
        if (!this.jsVM || !this.jsVM.runtime) return;
        const targets = this.jsVM.runtime.targets;
        if (!targets) return;

        try {
            const entityIds = this.rustRuntime.entity_ids();
            const entityNames = this.rustRuntime.entity_names();

            for (let ei = 0; ei < entityIds.length; ei++) {
                const name = entityNames[ei];
                if (!name) continue;

                const target = targets.find(t => t && t.sprite && t.sprite.name === name);
                if (!target) continue;

                try {
                    if (!target.isStage) {
                        const transform = this.rustRuntime.get_sprite_transform(ei);
                        if (transform) {
                            const dx = Math.abs(target.x - transform.x);
                            const dy = Math.abs(target.y - transform.y);
                            if (dx > 0.01 || dy > 0.01) {
                                if (typeof target.setXY === 'function') {
                                    target.setXY(transform.x, transform.y);
                                } else {
                                    target.x = transform.x;
                                    target.y = transform.y;
                                }
                            }

                            if (Math.abs(target.direction - transform.direction) > 0.01) {
                                if (typeof target.setDirection === 'function') {
                                    target.setDirection(transform.direction);
                                } else {
                                    target.direction = transform.direction;
                                }
                            }

                            if (Math.abs(target.size - transform.size) > 0.01) {
                                if (typeof target.setSize === 'function') {
                                    target.setSize(transform.size);
                                } else {
                                    target.size = transform.size;
                                }
                            }
                        }

                        const appearance = this.rustRuntime.get_sprite_appearance(ei);
                        if (appearance) {
                            if (target.visible !== appearance.visible) {
                                if (typeof target.setVisible === 'function') {
                                    target.setVisible(appearance.visible);
                                } else {
                                    target.visible = appearance.visible;
                                }
                            }

                            if (target.currentCostume !== appearance.costumeIndex) {
                                if (typeof target.setCostume === 'function') {
                                    target.setCostume(appearance.costumeIndex);
                                } else {
                                    target.currentCostume = appearance.costumeIndex;
                                }
                            }

                            if (appearance.effects && typeof target.setEffect === 'function') {
                                const effectNames = ['color', 'fisheye', 'whirl', 'pixelate', 'mosaic', 'brightness', 'ghost'];
                                for (const effectName of effectNames) {
                                    const newVal = appearance.effects[effectName] || 0;
                                    const oldVal = target.effects ? (target.effects[effectName] || 0) : 0;
                                    if (Math.abs(newVal - oldVal) > 0.01) {
                                        target.setEffect(effectName, newVal);
                                    }
                                }
                            }
                        }
                    }

                    // Sync variables and lists
                    this.syncVariables(target, ei);
                } catch {
                    // skip this entity
                }
            }

            try {
                if (this.jsVM.runtime.renderer) {
                    this.jsVM.runtime.renderer.draw();
                }
            } catch {
                // ignore
            }

            try {
                this.jsVM.runtime.emit('TARGETS_UPDATE', false);
            } catch {
                // ignore
            }
        } catch (e) {
            // ignore sync errors
        }
    }

    syncVariables(target, entityIdx) {
        if (!this.rustRuntime || !target) return;
        try {
            const allVars = this.rustRuntime.getAllVariables();
            if (!allVars) return;

            for (let i = 0; i < allVars.length; i++) {
                const varInfo = allVars[i];
                if (varInfo.entityIdx !== entityIdx) continue;

                const varName = varInfo.varName;
                const isList = varInfo.isList;
                const newValue = varInfo.value;

                // Find the variable in the target's variables
                for (const varId in target.variables) {
                    const variable = target.variables[varId];
                    if (variable && variable.name === varName) {
                        if (isList && variable.type === 'list') {
                            // Compare arrays
                            let changed = false;
                            if (Array.isArray(newValue) && Array.isArray(variable.value)) {
                                if (newValue.length !== variable.value.length) {
                                    changed = true;
                                } else {
                                    for (let j = 0; j < newValue.length; j++) {
                                        if (newValue[j] !== variable.value[j]) {
                                            changed = true;
                                            break;
                                        }
                                    }
                                }
                            } else {
                                changed = true;
                            }
                            if (changed) {
                                variable.value = Array.isArray(newValue) ? [...newValue] : [];
                            }
                        } else if (!isList && variable.type !== 'list') {
                            // Scalar variable
                            if (variable.value !== newValue) {
                                variable.value = newValue;
                            }
                        }
                        break;
                    }
                }
            }
        } catch (e) {
            // ignore sync errors
        }
    }

    destroy() {
        this.rustStopAll();

        if (this.originalRuntimeStep && this.jsVM && this.jsVM.runtime) {
            this.jsVM.runtime._step = this.originalRuntimeStep;
        }

        if (this.originalLoadProject && this.jsVM) {
            this.jsVM.loadProject = this.originalLoadProject;
        }

        this.rustRuntime = null;
        this.initialized = false;
        this.projectLoaded = false;
    }
}

export default RustVmBridge;
