# web/kit — the estate WebGPU runtime + packager, in-tree

Vendored copy of the estate WebGPU kit — the runtime closure
(runtime.js, glb.js, mat4.js, webgpu.js, shaders.js),
package-game.mjs, and the game-proof harness
(verify/game-proof.mjs) — folded into ardor under the
Owner's 2026-12-27 ruling: each tree carries its own copy;
there is no shared kit repo. Provenance: the kit of record
at hatch `~/workspace/webgpu-capability-20261226/kit/`
(historical record). The copies here were byte-identical to
it at fold time and are now ardor's own to evolve.

Ardor's hook is the `web_package` tool (group 9, release
handoff): it validates a project's web inputs and drives
package-game.mjs from here, returning the bundle manifest.
The proof harness runs against a packaged bundle:

    node web/kit/verify/game-proof.mjs --bundle <bundle-dir>
