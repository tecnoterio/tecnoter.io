// The WebGL2 display.
//
// This is a spike, and it exists to answer one question: can the terminal be
// drawn as pixels without becoming unreadable? The thing that would sink it is
// not the drawing, it is the text — a canvas is a bitmap, so the text has to
// also exist in the page for selection, Ctrl+F and screen readers. So the
// answer is two layers that must stay in step:
//
//   <canvas>          the pixels, drawn from the cell grid in Rust
//   <div id="mirror"> the same text, transparent, on top
//
// The mirror is not a fallback. It is always present, and the canvas is drawn
// over it at a lower opacity only if the text ever needs to be hidden behind
// it. Selection and find-in-page work because the mirror is real text.
//
// The grid, the wrapping and the scrolling are in Rust. This file measures the
// viewport, uploads a glyph atlas, and draws. It decides nothing.

const FLOATS_PER_CELL = 8;

// The two shaders, verbatim. Kept as one canonical pair so the vertex and
// fragment sides cannot drift apart.
const SHADER = {
  vertex: `#version 300 es
in float aGlyph;
in vec3 aFg;
in vec3 aBg;
in float aAttr;

uniform vec2 uAtlasGrid;  // glyph columns and rows in the atlas
uniform vec2 uCell;       // cell size in pixels
uniform vec2 uGrid;       // grid columns and rows
uniform vec2 uOrigin;     // grid origin in pixels
uniform vec2 uCanvas;     // canvas size in pixels, for pixels -> clip space

out vec2 vUv;
out vec3 vFg;
out vec3 vBg;
out float vAttr;
out vec2 vQuad;

void main() {
  int cols = int(uGrid.x);
  int row = gl_InstanceID / cols;
  int col = gl_InstanceID - row * cols;

  // One quad per cell, in pixels, mapped into clip space.
  vec2 pixel = uOrigin + vec2(float(col) * uCell.x, float(row) * uCell.y);
  vec2 p0 = pixel / uCanvas;
  vec2 p1 = (pixel + uCell) / uCanvas;
  vec2 quad = vec2(
    float((gl_VertexID & 1) == 0 ? 0 : 1),
    float((gl_VertexID & 2) == 0 ? 0 : 1)
  );
  gl_Position = vec4(mix(p0, p1, quad) * 2.0 - 1.0, 0.0, 1.0);
  gl_Position.y = -gl_Position.y;

  // Position within the glyph's cell in the atlas. Row 0 is the top of the
  // texture, which is v=0 in WebGL's convention, so no flip is needed here.
  int glyph = int(aGlyph);
  int gx = glyph - (glyph / int(uAtlasGrid.x)) * int(uAtlasGrid.x);
  int gy = glyph / int(uAtlasGrid.x);
  vUv = (vec2(float(gx), float(gy)) + quad) / uAtlasGrid;

  vFg = aFg;
  vBg = aBg;
  vAttr = aAttr;
  vQuad = quad;
}`,
  fragment: `#version 300 es
precision highp float;

in vec2 vUv;
in vec3 vFg;
in vec3 vBg;
in float vAttr;
in vec2 vQuad;

uniform sampler2D uAtlas;

out vec4 outColor;

void main() {
  // The atlas is drawn white on transparent, so red is the coverage.
  float mask = texture(uAtlas, vUv).r;

  // Coverage, so the background composites under an anti-aliased edge rather
  // than the colour being multiplied into it.
  vec3 rgb = mix(vBg, vFg, mask);

  // Underline: a run of the foreground across the bottom of the cell, taken
  // from the quad position rather than a second sample from the atlas.
  if (vAttr >= 2.0 && vQuad.y > 0.88) {
    rgb = vFg;
  }

  outColor = vec4(rgb, 1.0);
}`}

/// Drawn in place of a character the atlas does not carry.
export class CanvasRenderer {
  constructor(container, { kernel, font, preserveDrawingBuffer = false } = {}) {
    this.container = container;
    this.kernel = kernel;
    // Read the font from the container rather than carrying a copy. The cell
    // metrics come from the font, so a copy here that drifted from the
    // stylesheet would leave the mirror's text not lining up with the pixels
    // drawn over it.
    this.font = font || this.readFont();
    // The kernel's own list of displayable characters, or ASCII if it could not
    // be asked — a renderer with no glyphs cannot draw anything, and failing
    // loudly beats drawing a black screen.
    this.charset = kernel.terminal_charset
      ? kernel.terminal_charset()
      : Array.from({ length: 95 }, (_, i) => String.fromCharCode(32 + i));

    // Characters the shell draws as something else, for the canvas's sake.
    this.substitutions = new Map(
      (kernel.glyph_substitutions ? kernel.glyph_substitutions() : []).map((pair) => {
        const [from, to] = pair.split('\t');
        return [from, to];
      }),
    );
    // Reading the canvas back after it has been presented returns nothing
    // unless the buffer is kept. Tests need that; production does not, and it
    // is not free, so it is opt-in rather than always on.
    this.preserveDrawingBuffer = preserveDrawingBuffer;
    this.cols = 0;
    this.rows = 0;
    this.cellW = 0;
    this.cellH = 0;
    this.atlas = null;
    this.dirty = false;
    this.build();
  }

  build() {
    this.container.innerHTML = `
      <canvas id="gl" aria-hidden="true"></canvas>
      <div id="mirror" role="log" aria-label="Terminal output"></div>
    `;
    this.canvas = this.container.querySelector('#gl');
    this.mirror = this.container.querySelector('#mirror');

    const gl = this.canvas.getContext('webgl2', {
      // The canvas is decorative; the mirror carries the accessibility.
      alpha: false,
      antialias: false,
      preserveDrawingBuffer: this.preserveDrawingBuffer,
    });
    if (!gl) {
      // Worth failing loudly: the spike's whole premise is that this path
      // works, and a silent fallback would hide the answer.
      this.mirror.textContent = 'WebGL2 is unavailable; showing text only.';
      this.ok = false;
      return;
    }
    this.ok = true;
    this.gl = gl;
    this.program = this.buildProgram();
    this.buildAtlas();

    this.measure();
    this.observeResize();
  }

  /**
   * The atlas is rasterised from a font, and a font that has not loaded yet
   * measures and draws as the fallback. Rasterising first would bake the
   * fallback into the texture and never notice the real font arriving, so the
   * atlas is built again once the font is in.
   */
  async whenFontReady() {
    if (!document.fonts) return false;
    try {
      // The size the container actually uses, so the browser does not skip the
      // load as irrelevant, and the family it declares.
      const style = getComputedStyle(this.container);
      const family = (style.fontFamily || 'monospace').split(',')[0].trim().replace(/^['"]|['"]$/g, '');
      await document.fonts.load(`${style.fontSize || '16px'} ${family}`);
      await document.fonts.ready;
    } catch (error) {
      // A font that fails to load is not fatal: the atlas still draws, using
      // whatever the browser has. It is worth saying so, because a silently
      // wrong-looking terminal is hard to report.
      console.warn('terminal font did not load, rasterising with the fallback:', error);
      return false;
    }
    this.buildAtlas();
    this.fit();
    this.dirty = true;
    return true;
  }

  /** The font the container is actually rendering with. */
  readFont() {
    const style = getComputedStyle(this.container);
    const family = style.fontFamily || 'monospace';
    const size = style.fontSize || '16px';
    return `${size} ${family}`;
  }

  buildProgram() {
    const gl = this.gl;
    const compile = (type, source) => {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
        throw new Error('shader: ' + gl.getShaderInfoLog(shader));
      }
      return shader;
    };
    const program = gl.createProgram();
    gl.attachShader(program, compile(gl.VERTEX_SHADER, SHADER.vertex));
    gl.attachShader(program, compile(gl.FRAGMENT_SHADER, SHADER.fragment));
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      throw new Error('link: ' + gl.getProgramInfoLog(program));
    }
    return program;
  }

  /**
   * Rasterise the shell's charset into one texture, and draw a box for
   * anything it has no glyph for.
   *
   * The glyph list is the kernel's, not this file's: the shell knows what the
   * entity decoder can emit, what the built-in screens draw, and what it
   * substitutes for content the font cannot show. A hand-written list here
   * drifted from all three — the site's own pages contained an em dash, a
   * telephone and a briefcase, and none of the three had a glyph.
   *
   * The box is drawn rather than typed. A notdef taken from the font depends on
   * the font having a geometric shape, and the family the site ships has none,
   * so it rendered as nothing at all: characters silently disappeared, which is
   * the worst thing this display can do.
   */
  buildAtlas() {
    const gl = this.gl;
    if (!gl) return;
    const unique = [...new Set(this.charset)];

    // One slot past the glyphs, for the box. The atlas is sized to include it.
    const notdef = unique.length;
    const cols = 16;
    const rows = Math.ceil((unique.length + 1) / cols);

    const probe = document.createElement('canvas').getContext('2d');
    probe.font = this.font;

    // The cell is the LETTER advance, not the widest glyph. Sizing by the widest
    // is tempting and wrong: a handful of wide block and box-drawing characters
    // then make every column as wide as those, and the grid drops to a third of
    // its columns. A terminal grid is uniform by definition, so a glyph that
    // does not fit is clipped — which the per-glyph clip below handles.
    const cellW = Math.max(1, Math.ceil(probe.measureText('M').width));
    const cellH = Math.max(1, Math.ceil(parseFloat(this.font) * 1.6));

    const atlas = document.createElement('canvas');
    atlas.width = cols * cellW;
    atlas.height = rows * cellH;
    const ctx = atlas.getContext('2d');
    ctx.font = this.font;
    ctx.fillStyle = '#fff';
    ctx.textBaseline = 'top';

    const index = new Map();
    unique.forEach((glyph, i) => {
      index.set(glyph, i);
      const x = (i % cols) * cellW;
      const y = Math.floor(i / cols) * cellH;
      // Clip each glyph to its own cell, so one that is wider than the rest
      // cannot bleed into its neighbour and be sampled as part of it.
      ctx.save();
      ctx.beginPath();
      ctx.rect(x, y, cellW, cellH);
      ctx.clip();
      ctx.fillText(glyph, x, y);
      ctx.restore();
    });

    // The box. Drawn, not typed, so it does not depend on the font.
    const nx = (notdef % cols) * cellW;
    const ny = Math.floor(notdef / cols) * cellH;
    const inset = Math.max(1, Math.round(cellW * 0.2));
    ctx.strokeStyle = '#fff';
    ctx.lineWidth = Math.max(1, Math.round(cellH * 0.07));
    ctx.strokeRect(
      nx + inset,
      ny + cellH * 0.22,
      Math.max(1, cellW - inset * 2),
      Math.max(1, cellH * 0.56),
    );

    this.atlasCanvas = atlas;
    this.atlas = { index, cols, rows, cellW, cellH, notdef };
    this.measureNotdef();

    // Hand the atlas to the GPU. Built fresh each time because the atlas is
    // rasterised again when the font finally loads, and uploading on rebuild is
    // what keeps the texture and the font in step.
    this.texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, this.texture);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, atlas);
    // Sampled at texel centres, so LINEAR is enough, and it keeps thin glyphs
    // like `─` from blurring into their neighbours.
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  }

  /**
   * Read the box back off the atlas rather than assuming it drew. If it did
   * not, a character with no glyph would be invisible rather than marked.
   */
  measureNotdef() {
    const { cols, cellW, cellH, notdef } = this.atlas;
    const ctx = this.atlasCanvas.getContext('2d');
    const x = (notdef % cols) * cellW;
    const y = Math.floor(notdef / cols) * cellH;
    const data = ctx.getImageData(x, y, cellW, cellH).data;
    for (let p = 3; p < data.length; p += 4) {
      if (data[p] > 10) { this.notdefIsVisible = true; return; }
    }
    this.notdefIsVisible = false;
  }

  // Cell metrics from the same font the atlas was rasterised with, so glyphs and
  // cells cannot disagree.
  measure() {
    const probe = document.createElement('canvas').getContext('2d');
    probe.font = this.font;
    const m = probe.measureText('M');
    this.cellW = this.atlas ? this.atlas.cellW : Math.ceil(m.width);
    this.cellH = this.atlas ? this.atlas.cellH : Math.ceil(parseFloat(this.font) * 1.6);
  }

  // Adaptive: the grid is whatever fits, not 80x24.
  fit() {
    const rect = this.container.getBoundingClientRect();
    const cols = Math.max(20, Math.floor(rect.width / this.cellW));
    const rows = Math.max(4, Math.floor(rect.height / this.cellH));
    if (cols === this.cols && rows === this.rows) return false;

    this.cols = cols;
    this.rows = rows;
    this.canvas.width = cols * this.cellW;
    this.canvas.height = rows * this.cellH;
    this.canvas.style.width = `${cols * this.cellW}px`;
    this.canvas.style.height = `${rows * this.cellH}px`;

    // The kernel re-wraps; it decides how the text lands, not this file.
    this.kernel.screen_resize(cols, rows);
    this.dirty = true;
    return true;
  }

  observeResize() {
    if (typeof ResizeObserver === 'undefined') return;
    this.observer = new ResizeObserver(() => {
      if (this.fit()) this.draw();
    });
    this.observer.observe(this.container);
  }

  write(text) {
    this.kernel.screen_write(text);
    this.dirty = true;
  }

  draw() {
    if (!this.ok || !this.dirty) return;
    this.dirty = false;

    const gl = this.gl;
    const [cols, rows] = this.kernel.screen_size();
    const cells = this.kernel.screen_cells();
    const cellCount = cols * rows;

    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.clearColor(0, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(this.program);

    const buffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);

    // The kernel hands back a glyph code point per cell; map to atlas indices
    // here, because the atlas is a property of this renderer and the kernel has
    // no business knowing which characters it happened to pack.
    const notdef = this.atlas.notdef;
    const mapped = new Float32Array(cellCount * FLOATS_PER_CELL);
    let missingGlyphs = 0;
    let substitutions = 0;
    for (let i = 0; i < cellCount; i++) {
      const o = i * FLOATS_PER_CELL;
      const glyph = String.fromCodePoint(Math.max(32, cells[o] | 0));
      // A character the shell substitutes for — emoji, which a canvas has no
      // system font to fall back to — is drawn as the icon it stands in for.
      const wanted = this.substitutions.get(glyph) || glyph;
      const known = this.atlas.index.has(wanted);
      if (!known) missingGlyphs++;
      if (this.substitutions.has(glyph)) substitutions++;  else if (!known) missingGlyphs++;
      for (let k = 0; k < FLOATS_PER_CELL; k++) mapped[o + k] = cells[o + k];
      mapped[o] = known ? this.atlas.index.get(wanted) : notdef;
    }
    this.missingGlyphs = missingGlyphs;
    this.substitutedGlyphs = substitutions;
    gl.bufferData(gl.ARRAY_BUFFER, mapped, gl.DYNAMIC_DRAW);

    const stride = FLOATS_PER_CELL * 4;
    const attribute = (name, size, offset) => {
      const loc = gl.getAttribLocation(this.program, name);
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, size, gl.FLOAT, false, stride, offset);
      gl.vertexAttribDivisor(loc, 1);
    };
    attribute('aGlyph', 1, 0);
    attribute('aFg', 3, 4);
    attribute('aBg', 3, 16);
    attribute('aAttr', 1, 28);

    const uniform = (name) => gl.getUniformLocation(this.program, name);
    gl.uniform2f(uniform('uAtlasGrid'), this.atlas.cols, this.atlas.rows);
    gl.uniform2f(uniform('uCell'), this.cellW, this.cellH);
    gl.uniform2f(uniform('uGrid'), cols, rows);
    // Clip-space origin: the grid starts at the bottom-left.
    gl.uniform2f(uniform('uOrigin'), 0, this.canvas.height - rows * this.cellH);
    gl.uniform2f(uniform('uCanvas'), this.canvas.width, this.canvas.height);
    gl.uniform1i(uniform('uAtlas'), 0);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.texture);

    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, cellCount);

    // The mirror. This is the accessibility path and it is not optional: the
    // canvas cannot be selected, found or read aloud.
    this.mirror.textContent = this.kernel.screen_text();
  }

  // Read the fallback glyph's own cell back off the atlas canvas rather than
  // guessing: if it drew nothing, a missing character would be invisible.
  start() {
    const loop = () => {
      this.draw();
      this.frame = requestAnimationFrame(loop);
    };
    loop();
  }

  destroy() {
    if (this.frame) cancelAnimationFrame(this.frame);
    if (this.observer) this.observer.disconnect();
  }
}
