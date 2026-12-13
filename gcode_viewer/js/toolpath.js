// Both viewers use this module. Inject Three because PrettyGCode ships r108
// and the Svelte app bundles a newer release.
const fallback = [0x58b8bd, 0xf3a358, 0x8795ea, 0xe87589];

function rgb(value) {
    if (typeof value !== 'string') return undefined;
    const match = /^#?([a-f\d]{6})(?:[a-f\d]{2})?$/i.exec(value.trim());
    return match ? parseInt(match[1], 16) : undefined;
}

// XY-plane arcs, including full circles and signed radius notation.
function arcPoints(from, to, args, clockwise, emit) {
    const dx = to.x - from.x, dy = to.y - from.y;
    let i = args.i || 0, j = args.j || 0;
    if (args.r) {
        const chord = Math.hypot(dx, dy);
        if (!chord) return;
        const offset = Math.sqrt(Math.max(0, args.r ** 2 / chord ** 2 - 0.25))
            * (clockwise === (args.r > 0) ? -1 : 1);
        i = dx / 2 - dy * offset;
        j = dy / 2 + dx * offset;
    }
    const radius = Math.hypot(i, j);
    const start = Math.atan2(-j, -i);
    const fullCircle = dx === 0 && dy === 0 && radius > 0;
    let sweep;
    if (fullCircle) {
        // Signed zero can put identical endpoints on opposite sides of ±π.
        sweep = clockwise ? -2 * Math.PI : 2 * Math.PI;
    } else {
        sweep = Math.atan2(dy - j, dx - i) - start;
        if (clockwise && sweep >= 0) sweep -= 2 * Math.PI;
        if (!clockwise && sweep <= 0) sweep += 2 * Math.PI;
    }
    // Keep chord error below 0.025 mm, bounding work for malformed radii.
    const step = 2 * Math.acos(Math.max(-1, 1 - 0.025 / radius));
    const count = Math.min(4096, Math.max(fullCircle ? 3 : 1, Math.ceil(Math.abs(sweep) / step)));
    let last = from;
    for (let k = 1; k < count; k++) {
        const angle = start + sweep * k / count;
        const point = {
            x: from.x + i + radius * Math.cos(angle),
            y: from.y + j + radius * Math.sin(angle),
            z: from.z + (to.z - from.z) * k / count,
        };
        emit(last, point);
        last = point;
    }
    emit(last, to);
}

// Use a 1 mm midpoint grid when adjacent slices don't follow the same
// order. Bound the candidate count even for repeated or very short moves.
function wallIndex(segments) {
    const cells = new Map();
    for (let i = 0; i < segments.length; i += 8) {
        const x = Math.floor((segments[i] + segments[i + 3]) / 2);
        const y = Math.floor((segments[i + 1] + segments[i + 4]) / 2);
        const key = x * 65536 + y;
        let bucket = cells.get(key);
        if (!bucket) cells.set(key, bucket = []);
        if (bucket.length < 16) bucket.push(i);
    }
    return cells;
}

// Match both endpoints, allowing reversed print direction and small offsets
// on sloping walls. Never bridge a vertical gap between separate features.
function wallDistance(a, i, b, j) {
    if (Math.abs(a[i + 5] - (b[j + 5] - b[j + 7])) > .001) return Infinity;
    const dx = b[j + 3] - b[j], dy = b[j + 4] - b[j + 1];
    const dot = (a[i + 3] - a[i]) * dx + (a[i + 4] - a[i + 1]) * dy;
    const start = dot < 0 ? i + 3 : i;
    const end = dot < 0 ? i : i + 3;
    return Math.max(
        (a[start] - b[j]) ** 2 + (a[start + 1] - b[j + 1]) ** 2,
        (a[end] - b[j + 3]) ** 2 + (a[end + 1] - b[j + 4]) ** 2,
    );
}

// Mark shared horizontal faces. Slivers of these faces alternating with
// vertical faces at subpixel spacing cause moiré when viewed from above.
function matchWalls(lower, upper) {
    const a = lower.segments, b = upper.segments;
    let cells;
    for (let j = 0; j < b.length; j += 8) {
        const radius = Math.min(.5, b[j + 6] * .5);
        let best = radius * radius, match = -1;
        if (j < a.length && wallDistance(a, j, b, j) < best) {
            match = j;
        } else {
            cells ??= wallIndex(a);
            const x = (b[j] + b[j + 3]) / 2, y = (b[j + 1] + b[j + 4]) / 2;
            for (let u = Math.floor(x - radius); u <= Math.floor(x + radius); u++) {
                for (let v = Math.floor(y - radius); v <= Math.floor(y + radius); v++) {
                    const bucket = cells.get(u * 65536 + v);
                    if (!bucket) continue;
                    for (const i of bucket) {
                        const distance = wallDistance(a, i, b, j);
                        if (distance < best) {
                            best = distance;
                            match = i;
                        }
                    }
                }
            }
        }
        if (match >= 0) {
            lower.covered[match / 8] |= 1; // top
            upper.covered[j / 8] |= 2; // bottom
        }
    }
}

// Search from the footer first. A thumbnail may push the configuration
// several chunks back. Only carry the start of a split line for its value.
async function firmwareFlavor(file, signal) {
    const pattern = /^[ \t]*;[ \t]*(?:FLAVOR[ \t]*:|gcode_flavor[ \t]*=)[ \t]*(\w+)/im;
    let carry = '';
    for (let end = file.size; end > 0;) {
        signal.throwIfAborted();
        const start = Math.max(0, end - 256 * 1024);
        const chunk = await file.slice(start, end).text() + carry;
        const first = start === 0 ? 0 : chunk.indexOf('\n') + 1;
        if (first || start === 0) {
            const match = pattern.exec(chunk.slice(first));
            if (match) return match[1].toLowerCase();
        }
        carry = chunk.slice(0, first || chunk.length).replace(/[ \t]+/g, ' ').slice(0, 1024);
        end = start;
    }
}

export async function readToolpath(response, signal, filamentColors = []) {
    const layers = [];
    let palette = [];
    let position = { x: 0, y: 0, z: 0, e: 0 };
    // Keep the download in a browser-backed Blob, not a file-sized JS string.
    const file = await response.blob();
    const flavor = await firmwareFlavor(file, signal);
    let relative = false, relativeE, tool = 0, offset = 0;
    let width = 0.45, height = 0.2, explicitHeight;
    let z, lastDepositZ, segments = [], tools = [], offsets = [];

    function flush() {
        if (!tools.length) return;
        layers.push({ z, segments: new Float32Array(segments), tools: new Uint8Array(tools),
            offsets: new Uint32Array(offsets), covered: new Uint8Array(tools.length) });
        if (layers.length > 1) matchWalls(layers[layers.length - 2], layers[layers.length - 1]);
        segments = [];
        tools = [];
        offsets = [];
    }

    function deposit(a, b) {
        if (a.x === b.x && a.y === b.y) return;
        // In spiral mode every segment rises slightly. Batch a revolution's
        // worth of height while preserving each endpoint's real Z coordinate.
        // Rounded spiral moves can be flat. Only a change in Z between
        // extrusions signals a separate travel to a new layer.
        const stepped = a.z !== lastDepositZ && a.z === b.z;
        if (z === undefined || Math.abs(b.z - z) >= (stepped ? 0.00001 : height - 0.00001)) {
            flush();
            const step = b.z - (z ?? 0);
            height = explicitHeight ?? (step >= 0.025 && step <= 1 ? step : height);
            z = b.z;
        }
        lastDepositZ = b.z;
        segments.push(a.x, a.y, a.z, b.x, b.y, b.z, width, height);
        tools.push(tool);
        offsets.push(offset);
    }

    function parse(raw) {
        offset += raw.length + 1;
        const line = raw.trim();
        if (line.startsWith(';')) {
            const colors = /^;\s*(?:filament|extruder)_colou?r\s*=\s*(.+)/i.exec(line);
            if (colors && (!palette.length || /filament/i.test(colors[0]))) {
                palette = colors[1].split(/[;,]/).map(rgb);
            }
            const dimension = /^;\s*(?:LINE_|LAYER_)?(WIDTH|HEIGHT)\s*:\s*([\d.]+)/i.exec(line);
            if (dimension) {
                const mm = Number(dimension[2]);
                if (mm > 0 && mm <= 5) {
                    if (dimension[1].toUpperCase() === 'WIDTH') width = mm;
                    else explicitHeight = mm;
                }
            }
            return;
        }
        const command = /^([GMT])0*(\d+)/i.exec(line);
        if (!command) return;
        const code = command[1].toUpperCase() + command[2];
        if (code[0] === 'T') {
            if (+command[2] < 255) tool = +command[2];
            return;
        }
        if (code === 'M82' || code === 'M83') {
            relativeE = code === 'M83';
            return;
        }
        if (code === 'G90' || code === 'G91') {
            relative = code === 'G91';
            if (flavor?.startsWith('marlin')) relativeE = undefined;
            return;
        }
        if (!['G0', 'G1', 'G2', 'G3', 'G92'].includes(code)) return;
        const args = {};
        const fields = /([XYZEIJR])\s*([-+]?(?:\d+\.?\d*|\.\d+))/gi;
        const comment = line.indexOf(';');
        let field;
        while ((field = fields.exec(line)) && (comment < 0 || field.index < comment)) {
            args[field[1].toLowerCase()] = Number(field[2]);
        }
        if (code === 'G92') {
            Object.assign(position, args);
            return;
        }
        const extrudeRelative = flavor === 'klipper' ? relative || relativeE : relativeE ?? relative;
        const next = {
            x: args.x === undefined ? position.x : args.x + (relative ? position.x : 0),
            y: args.y === undefined ? position.y : args.y + (relative ? position.y : 0),
            z: args.z === undefined ? position.z : args.z + (relative ? position.z : 0),
            e: args.e === undefined ? position.e : args.e + (extrudeRelative ? position.e : 0),
        };
        if (next.e > position.e) {
            if (code === 'G2' || code === 'G3') arcPoints(position, next, args, code === 'G2', deposit);
            else deposit(position, next);
        }
        position = next;
    }

    const reader = file.stream().getReader();
    try {
        const decoder = new TextDecoder();
        let pending = '', lastYield = performance.now();
        while (true) {
            signal.throwIfAborted();
            const { value, done } = await reader.read();
            const lines = (pending + decoder.decode(value, { stream: !done })).split('\n');
            pending = lines.pop();
            for (const line of lines) parse(line);
            if (done) break;
            if (performance.now() - lastYield > 16) {
                await new Promise(resolve => setTimeout(resolve, 0));
                lastYield = performance.now();
            }
        }
        if (pending) parse(pending);
    } finally {
        reader.releaseLock();
    }
    flush();
    const supplied = await filamentColors;
    const colors = Array.from({ length: 256 }, (_, i) =>
        rgb(supplied[i]) ?? palette[i] ?? fallback[i % fallback.length]);
    return { layers, colors };
}

// Limit supersampling on wide desktop displays and high-density phones.
export function previewPixelRatio(width, height) {
    return Math.min(2, Math.max(1.75, window.devicePixelRatio), Math.max(1, Math.sqrt(4000000 / (width * height))));
}

// A single indexed, flattened bead cross-section is instanced along each
// deposited move. Width and height are in mm. Z is the top of the bead.
export function beadMaterial(THREE, highlight = false) {
    return new THREE.ShaderMaterial({
        extensions: { derivatives: true }, // WebGL 1 in the standalone viewer
        uniforms: { emphasis: { value: highlight ? 1.12 : 1 } },
        vertexShader: `
            attribute vec3 startPoint, endPoint, pigment;
            attribute vec2 sizeMM, joins;
            attribute float covered;
            varying vec3 tint, side, up, eye;
            varying vec2 section;
            varying vec2 coverage;
            void main() {
                vec2 forward = normalize(endPoint.xy - startPoint.xy);
                vec3 across = vec3(-forward.y, forward.x, 0.);
                vec3 p = mix(startPoint, endPoint, position.x);
                float turn = mix(joins.x, joins.y, position.x);
                if (turn > 1.) {
                    p.xy += forward * (position.x - .5) * sizeMM.x * .55;
                } else {
                    across.xy += forward * turn;
                }
                p += across * position.y * sizeMM.x * .5;
                p.z += (position.z - 1.) * sizeMM.y * .5;
                // Keep sharp corners flat while smoothing short runs along curves.
                vec3 wall = vec3(-forward.y, forward.x, 0.);
                side = normalMatrix * (abs(turn) < .25 ? normalize(across) : wall);
                up = normalMatrix * vec3(0.,0.,1.);
                section = position.yz;
                // The inspected layer always exposes its top, even when
                // subsequent layers in the file normally cover it.
                coverage = vec2(${highlight ? '0.' : 'mod(covered, 2.)'}, floor(covered * .5));
                vec4 view = modelViewMatrix * vec4(p,1.);
                eye = -view.xyz;
                tint = pigment;
                gl_Position = projectionMatrix * view;
            }
        `,
        fragmentShader: `
            uniform float emphasis;
            varying vec3 tint, side, up, eye;
            varying vec2 section;
            varying vec2 coverage;
            void main() {
                // Shade a rounded shoulder without tessellating subpixel curves.
                float shoulder = smoothstep(.72, 1., abs(section.x));
                vec3 n = normalize(side * section.x * shoulder +
                    up * section.y * (1. - .82 * shoulder));
                #if __VERSION__ >= 300 || defined(GL_OES_standard_derivatives)
                    // The section spans [-1, 1]. Its changing coordinate measures
                    // how much of a strand fits inside one pixel, including at
                    // grazing angles. The constant coordinate identifies the face.
                    vec2 footprint = fwidth(section);
                    vec3 face = footprint.x > footprint.y
                        ? up * sign(section.y) : side * sign(section.x);
                    float fade = smoothstep(.16, .6, max(footprint.x, footprint.y));
                    if (footprint.x > footprint.y) {
                        bool stacked = (section.y > 0. ? coverage.x : coverage.y) > .5;
                        if (stacked) face = dot(side, eye) < 0. ? -side : side;
                    }
                    n = normalize(mix(n, face, fade));
                #endif
                vec3 key = normalize(vec3(-.55,.72,.56));
                vec3 v = normalize(eye);
                float diffuse = max(dot(n,key),0.);
                float sheen = pow(max(dot(n,normalize(key+v)),0.),22.);
                float rim = pow(1.-clamp(dot(n,v),0.,1.),3.);
                vec3 color = tint * (.50 + .54*diffuse + .08*n.y)
                    + vec3(.035 + .105*sheen + .065*rim);
                gl_FragColor = vec4(color * emphasis,1.);
            }
        `,
    });
}

export function layerMesh(THREE, layer, colors, material, thin = false, mirror = false) {
    const count = layer.tools.length * (mirror ? 2 : 1);
    const geometry = thin ? new THREE.BufferGeometry() : new THREE.InstancedBufferGeometry();
    const set = (geometry.setAttribute || geometry.addAttribute).bind(geometry);
    const data = mirror ? new Float32Array(count * 8) : layer.segments;
    const pigments = new Uint8Array(count * (thin ? 6 : 3));
    const bounds = new THREE.Box3();
    let maxWidth = 0, maxHeight = 0;
    const point = new THREE.Vector3();
    const lines = thin ? new Float32Array(count * 6) : null;
    for (let i = 0; i < count; i++) {
        const source = mirror ? i >> 1 : i;
        const reflected = mirror && i % 2;
        const base = i * 8;
        if (mirror) {
            for (let j = 0; j < 8; j++) data[base + j] = layer.segments[source * 8 + j];
            if (reflected) {
                // Only solid beads extend down from their supplied Z.
                const offset = thin ? 0 : data[base + 7];
                data[base + 2] = -data[base + 2] + offset;
                data[base + 5] = -data[base + 5] + offset;
            }
        }
        if (!thin) {
            maxWidth = Math.max(maxWidth, data[base + 6]);
            maxHeight = Math.max(maxHeight, data[base + 7]);
        }
        const color = colors[layer.tools[source]];
        for (let j = 0; j < 6; j += 3) {
            point.fromArray(data, base + j);
            bounds.expandByPoint(point);
            if (thin) point.toArray(lines, i * 6 + j);
            if (thin || !j) {
                const index = thin ? i * 6 + j : i * 3;
                for (let k = 0; k < 3; k++) {
                    pigments[index + k] = ((color >> (16 - 8 * k)) & 255) * (reflected ? 0.42 : 1);
                }
            }
        }
    }
    if (!thin) {
        // A miter can extend half a width both along and across a move.
        // This also encloses the shorter end caps. Z is the bead's top.
        const pad = maxWidth * Math.SQRT1_2;
        bounds.min.x -= pad;
        bounds.min.y -= pad;
        bounds.min.z -= maxHeight;
        bounds.max.x += pad;
        bounds.max.y += pad;
    }
    geometry.boundingBox = bounds;
    geometry.boundingSphere = bounds.getBoundingSphere(new THREE.Sphere());
    if (thin) {
        set('position', new THREE.BufferAttribute(lines, 3));
        set('color', new THREE.BufferAttribute(pigments, 3, true));
        return new THREE.LineSegments(geometry, material);
    }
    // A shared miter keeps neighboring runs watertight. Leave sharp
    // reversals and disconnected paths capped instead of forming spikes.
    const joins = new Float32Array(count * 2).fill(2);
    const stride = mirror ? 2 : 1;
    let start = 0;
    for (let i = 0; i < count; i += stride) {
        const a = i * 8;
        let next = i + stride;
        if (next >= count || data[a + 3] !== data[next * 8] || data[a + 4] !== data[next * 8 + 1]) {
            next = start;
            start = i + stride;
        }
        const b = next * 8;
        if (data[a + 3] !== data[b] || data[a + 4] !== data[b + 1] || data[a + 5] !== data[b + 2]) continue;
        const ax = data[a + 3] - data[a], ay = data[a + 4] - data[a + 1];
        const bx = data[b + 3] - data[b], by = data[b + 4] - data[b + 1];
        const turn = (ax * by - ay * bx) / (Math.hypot(ax, ay) * Math.hypot(bx, by) + ax * bx + ay * by);
        if (Math.abs(turn) <= 1) {
            for (let k = 0; k < stride; k++) {
                joins[(i + k) * 2 + 1] = -turn;
                joins[(next + k) * 2] = turn;
            }
        }
    }
    const covered = mirror ? new Uint8Array(count) : layer.covered;
    if (mirror) {
        for (let i = 0; i < count; i += 2) {
            const flags = layer.covered[i / 2];
            covered[i] = flags;
            covered[i + 1] = ((flags & 1) << 1) | (flags >> 1);
        }
    }
    set('covered', new THREE.InstancedBufferAttribute(covered, 1));
    set('joins', new THREE.InstancedBufferAttribute(joins, 2));
    const positions = [], indices = [];
    const ring = [[1,1],[-1,1],[-1,-1],[1,-1]];
    for (const end of [0, 1]) {
        for (const [y, z] of ring) positions.push(end, y, z);
    }
    for (let i = 0; i < 4; i++) {
        const next = (i + 1) % 4;
        indices.push(i, next, i + 4, next, next + 4, i + 4);
    }
    indices.push(0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7);
    geometry.setIndex(indices);
    set('position', new THREE.Float32BufferAttribute(positions, 3));
    const moves = new THREE.InstancedInterleavedBuffer(data, 8);
    set('startPoint', new THREE.InterleavedBufferAttribute(moves, 3, 0));
    set('endPoint', new THREE.InterleavedBufferAttribute(moves, 3, 3));
    set('sizeMM', new THREE.InterleavedBufferAttribute(moves, 2, 6));
    set('pigment', new THREE.InstancedBufferAttribute(pigments, 3, true));
    return new THREE.Mesh(geometry, material);
}

// Blur only the first layer's footprint, once per print. This grounds the
// part without a shadow-map pass over every layer whenever the camera moves.
export function contactShadow(THREE, layer, bounds) {
    if (layer.z > 1 || layer.z < 0) return null;
    const span = Math.max(bounds.max.x - bounds.min.x, bounds.max.y - bounds.min.y);
    const size = span + Math.max(6, span * 0.12);
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 512;
    const context = canvas.getContext('2d');
    if (!context) return null;
    const center = bounds.getCenter(new THREE.Vector3());
    const scale = canvas.width / size;
    context.translate(256, 256);
    context.scale(scale, -scale);
    context.translate(-center.x, -center.y);
    context.lineWidth = Math.max(layer.segments[6], size / 160);
    context.lineCap = 'round';
    context.beginPath();
    for (let i = 0; i < layer.segments.length; i += 8) {
        context.moveTo(layer.segments[i], layer.segments[i + 1]);
        context.lineTo(layer.segments[i + 3], layer.segments[i + 4]);
    }
    context.shadowColor = 'black';
    context.shadowBlur = 14;
    context.stroke();
    context.shadowBlur = 5;
    context.stroke();
    const texture = new THREE.CanvasTexture(canvas);
    const shadow = new THREE.Mesh(new THREE.PlaneGeometry(size, size),
        new THREE.MeshBasicMaterial({ map: texture, transparent: true, opacity: 0.52, depthWrite: false }));
    shadow.position.set(center.x, center.y, -0.015);
    return shadow;
}
