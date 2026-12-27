/* СЕССИЯ — отрисовка: WebGL2 с инстансингом (основной) и Canvas 2D (запасной вариант). */
(function () {
  'use strict';
  const G = (window.G = window.G || {});
  const MAX = 60000, ST = 14;
  const R = (G.render = {
    renderScale: 1, dprCap: 2, mode: 'none', gl: null, ctx: null, canvas: null, n: 0, data: new Float32Array(MAX * ST),
    camX: 0, camY: 0, vw: 1, vh: 1, dpr: 1, inst: 0, calls: 0, add: false, cullSprites: false, culled: 0,
    tex: null, prog: null, uCam: null, uTex: null, vao: null, ibuf: null, qbuf: null,
  });
  const VS = '#version 300 es\n' +
    'layout(location=0) in vec2 a_corner;\nlayout(location=1) in vec4 a_pos;\nlayout(location=2) in vec4 a_uv;\n' +
    'layout(location=3) in vec4 a_col;\nlayout(location=4) in vec2 a_misc;\nuniform vec4 u_cam;\n' +
    'out vec2 v_uv; out vec4 v_col; out float v_fl;\n' +
    'void main() {\n float c = cos(a_misc.x), s = sin(a_misc.x);\n vec2 l = a_corner * a_pos.zw;\n' +
    ' vec2 w = a_pos.xy + vec2(l.x * c - l.y * s, l.x * s + l.y * c);\n vec2 p = (w - u_cam.xy) * u_cam.zw * 2.0 - 1.0;\n' +
    ' gl_Position = vec4(p.x, -p.y, 0.0, 1.0);\n v_uv = mix(a_uv.xy, a_uv.zw, a_corner + 0.5);\n v_col = a_col; v_fl = a_misc.y;\n}\n';
  const FS = '#version 300 es\nprecision mediump float;\nuniform sampler2D u_tex;\n' +
    'in vec2 v_uv; in vec4 v_col; in float v_fl;\nout vec4 o;\n' +
    'void main() {\n' +
    ' if (v_fl <= -1.0) {\n' +
    '  float r = length(v_uv);\n  float edge = v_uv.x - r * cos(-1.0 - v_fl);\n' +
    '  float mask = (1.0 - smoothstep(0.985, 1.0, r)) * smoothstep(0.0, 0.012, edge);\n' +
    '  o = vec4(v_col.rgb, 1.0) * (v_col.a * mask);\n  return;\n }\n' +
    ' vec4 t = texture(u_tex, v_uv);\n vec4 c = vec4(t.rgb * v_col.rgb * v_col.a, t.a * v_col.a);\n' +
    ' c.rgb = mix(c.rgb, vec3(c.a), v_fl);\n o = c;\n}\n';
  const WHITE = { r: 1, g: 1, b: 1, css: '#fff' };
  const surfaces = {
    floor: { size: 256, path: 'floor_tile', base: '#242b30', tex: null, pattern: null },
    wall: { size: 128, path: 'wall_module', base: '#394344', tex: null, pattern: null },
  };
  const cache = {};

  /** Цвет из hex -> {r, g, b, css} (с кэшем). */
  R.col = function (hex) {
    let c = cache[hex];
    if (!c) {
      const n = parseInt(hex.slice(1), 16);
      c = cache[hex] = { r: ((n >> 16) & 255) / 255, g: ((n >> 8) & 255) / 255, b: (n & 255) / 255, css: hex };
    }
    return c;
  };
  R.WHITE = WHITE;

  function shader(gl, type, src) {
    const s = gl.createShader(type);
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    return s;
  }

  function initGL(canvas) {
    const gl = canvas.getContext('webgl2', { alpha: false, antialias: false, depth: false, stencil: false, powerPreference: 'high-performance' });
    if (!gl) throw new Error('webgl2 недоступен');
    const p = gl.createProgram();
    gl.attachShader(p, shader(gl, gl.VERTEX_SHADER, VS));
    gl.attachShader(p, shader(gl, gl.FRAGMENT_SHADER, FS));
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    R.prog = p; R.uCam = gl.getUniformLocation(p, 'u_cam'); R.uTex = gl.getUniformLocation(p, 'u_tex');
    R.vao = gl.createVertexArray();
    gl.bindVertexArray(R.vao);
    R.qbuf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, R.qbuf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-0.5, -0.5, 0.5, -0.5, -0.5, 0.5, 0.5, 0.5]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    R.ibuf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, R.ibuf);
    gl.bufferData(gl.ARRAY_BUFFER, R.data.byteLength, gl.DYNAMIC_DRAW);
    const bs = ST * 4;
    gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 4, gl.FLOAT, false, bs, 0); gl.vertexAttribDivisor(1, 1);
    gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 4, gl.FLOAT, false, bs, 16); gl.vertexAttribDivisor(2, 1);
    gl.enableVertexAttribArray(3); gl.vertexAttribPointer(3, 4, gl.FLOAT, false, bs, 32); gl.vertexAttribDivisor(3, 1);
    gl.enableVertexAttribArray(4); gl.vertexAttribPointer(4, 2, gl.FLOAT, false, bs, 48); gl.vertexAttribDivisor(4, 1);
    gl.bindVertexArray(null);
    R.tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, R.tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    R.gl = gl;
  }

  function loadSurfaces() {
    for (const surface of Object.values(surfaces)) {
      const img = new Image();
      img.onload = () => {
        const tile = document.createElement('canvas'), size = surface.size;
        tile.width = tile.height = size;
        const ctx = tile.getContext('2d');
        ctx.fillStyle = surface.base;
        ctx.fillRect(0, 0, size, size);
        ctx.drawImage(img, 0, 0, size, size);
        if (R.mode === 'canvas2d') {
          surface.pattern = R.ctx.createPattern(tile, 'repeat');
          return;
        }
        const gl = R.gl;
        surface.tex = gl.createTexture();
        gl.bindTexture(gl.TEXTURE_2D, surface.tex);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, tile);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
        gl.bindTexture(gl.TEXTURE_2D, R.tex);
      };
      img.src = '/assets/environment/' + surface.path + '.svg';
    }
  }

  R.init = function (canvas, force2d) {
    R.canvas = canvas;
    if (!force2d) {
      try { initGL(canvas); R.mode = 'webgl2'; loadSurfaces(); return; }
      catch (e) {
        console.warn('WebGL2 недоступен, переключаюсь на Canvas 2D:', e);
        const nc = document.createElement('canvas');
        nc.id = canvas.id;
        canvas.parentNode.replaceChild(nc, canvas);
        R.canvas = nc;
      }
    }
    R.ctx = R.canvas.getContext('2d');
    R.mode = 'canvas2d';
    loadSurfaces();
  };

  R.resize = function () {
    const dpr = Math.min(window.devicePixelRatio || 1, R.dprCap) * R.renderScale;
    R.dpr = dpr;
    const w = Math.max(2, Math.floor(window.innerWidth * dpr)), h = Math.max(2, Math.floor(window.innerHeight * dpr));
    if (R.canvas.width !== w || R.canvas.height !== h) { R.canvas.width = w; R.canvas.height = h; }
  };

  function uploadAtlas() {
    const gl = R.gl;
    gl.bindTexture(gl.TEXTURE_2D, R.tex);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, G.atlas.canvas);
    G.atlas.dirty = false;
  }

  R.begin = function (camX, camY, vw, vh) {
    R.camX = camX; R.camY = camY; R.vw = vw; R.vh = vh; R.n = 0; R.inst = 0; R.calls = 0; R.culled = 0;
    if (R.mode === 'webgl2') {
      const gl = R.gl;
      if (G.atlas.dirty) uploadAtlas();
      gl.viewport(0, 0, R.canvas.width, R.canvas.height);
      gl.clearColor(0.035, 0.05, 0.08, 1);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.useProgram(R.prog);
      gl.uniform4f(R.uCam, camX, camY, 1 / vw, 1 / vh);
      gl.uniform1i(R.uTex, 0);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindVertexArray(R.vao);
      gl.enable(gl.BLEND);
      R.add = false;
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    } else {
      const c = R.ctx;
      const sx = R.canvas.width / vw, sy = R.canvas.height / vh;
      c.setTransform(sx, 0, 0, sy, -camX * sx, -camY * sy);
      c.globalCompositeOperation = 'source-over';
      R.add = false;
      c.globalAlpha = 1;
      c.fillStyle = '#090d15';
      c.fillRect(camX, camY, vw, vh);
    }
  };

  R.flush = function () {
    if (R.mode !== 'webgl2' || R.n === 0) return;
    const gl = R.gl;
    gl.bindBuffer(gl.ARRAY_BUFFER, R.ibuf);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, R.data, 0, R.n * ST);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, R.n);
    R.inst += R.n; R.calls++; R.n = 0;
  };

  /** Режим смешивания: обычное или аддитивное (свечение). */
  R.blend = function (add) {
    if (add === R.add) return;
    R.flush();
    R.add = add;
    if (R.mode === 'webgl2') R.gl.blendFunc(gl_ONE, add ? gl_ONE : gl_ONE_MINUS_SRC_ALPHA);
    else R.ctx.globalCompositeOperation = add ? 'lighter' : 'source-over';
  };
  const gl_ONE = 1, gl_ONE_MINUS_SRC_ALPHA = 0x0303;

  function tile(surface, x, y, w, h, u, v) {
    if (R.mode === 'canvas2d') {
      R.ctx.fillStyle = surface.pattern || surface.base;
      R.ctx.fillRect(x, y, w, h);
      return;
    }
    if (!surface.tex) {
      R.rect(x, y, w, h, R.col(surface.base), 1);
      return;
    }
    const s = surface.size;
    R.spr({u0: u / s, v0: v / s, u1: (u + w) / s, v1: (v + h) / s},
      x + w / 2, y + h / 2, w, h, 0, WHITE, 1, 0);
  }

  R.floor = function (mapW, mapH) {
    const x = Math.max(0, R.camX), y = Math.max(0, R.camY);
    const w = Math.min(mapW, R.camX + R.vw) - x, h = Math.min(mapH, R.camY + R.vh) - y;
    if (w <= 0 || h <= 0) return;
    if (surfaces.floor.tex) R.gl.bindTexture(R.gl.TEXTURE_2D, surfaces.floor.tex);
    tile(surfaces.floor, x, y, w, h, x, y);
    R.flush();
    if (surfaces.floor.tex) R.gl.bindTexture(R.gl.TEXTURE_2D, R.tex);
  };

  R.walls = function (rects, cell, x0, y0, x1, y1) {
    const surface = surfaces.wall;
    if (surface.tex) R.gl.bindTexture(R.gl.TEXTURE_2D, surface.tex);
    for (const r of rects) {
      const x = r[0] * cell, y = r[1] * cell, w = r[2] * cell, h = r[3] * cell;
      if (x > x1 || y > y1 || x + w < x0 || y + h < y0) continue;
      const v = h < surface.size ? (surface.size - h) / 2 : y;
      tile(surface, x, y, w, h, x, v);
    }
    R.flush();
    if (surface.tex) R.gl.bindTexture(R.gl.TEXTURE_2D, R.tex);
  };

  // Optional v2 visibility exclusion. No center-only checks: a long beam
  // or rotated quad whose center is outside can still cross the viewport.
  // Strictly separated rotated AABBs are the only discarded instances.
  // Keep a conservative 2-world-unit raster margin at the screen border.
  function whollyOutside(x,y,w,h,rot) {
    const l=R.camX-2,t=R.camY-2,r=R.camX+R.vw+2,b=R.camY+R.vh+2;
    if(x>=l&&x<=r&&y>=t&&y<=b)return false;
    w=Math.abs(w)*.5;h=Math.abs(h)*.5;
    const reach=w+h;
    if(x+reach<l||x-reach>r||y+reach<t||y-reach>b)return true;
    if(rot){
      const c=Math.abs(Math.cos(rot)),s=Math.abs(Math.sin(rot));
      const dx=w*c+h*s,dy=w*s+h*c;w=dx;h=dy;
    }
    return x+w<l||x-w>r||y+h<t||y-h>b;
  }
  /** Спрайт атласа: центр (x, y), размеры (w, h), поворот, цвет-множитель, прозрачность, вспышка. */
  R.spr = function (s, x, y, w, h, rot, col, a, fl) {
    if(R.cullSprites&&whollyOutside(x,y,w,h,rot)){R.culled++;return;}
    if (R.mode === 'webgl2') {
      const d = R.data, o = R.n * ST;
      d[o] = x; d[o + 1] = y; d[o + 2] = w; d[o + 3] = h;
      d[o + 4] = s.u0; d[o + 5] = s.v0; d[o + 6] = s.u1; d[o + 7] = s.v1;
      if (col === WHITE) { d[o + 8] = 1; d[o + 9] = 1; d[o + 10] = 1; }
      else { d[o + 8] = col.r; d[o + 9] = col.g; d[o + 10] = col.b; }
      d[o + 11] = a; d[o + 12] = rot; d[o + 13] = fl;
      if (++R.n >= MAX) R.flush();
      return;
    }
    const c = R.ctx;
    if (s.name === 'white') {
      c.globalAlpha = a; c.fillStyle = col.css;
      if (rot) { c.save(); c.translate(x, y); c.rotate(rot); c.fillRect(-w / 2, -h / 2, w, h); c.restore(); }
      else c.fillRect(x - w / 2, y - h / 2, w, h);
      c.globalAlpha = 1; return;
    }
    const source = col === WHITE ? G.atlas.canvas : G.atlas.tint(s, col.css);
    const sx = col === WHITE ? s.x : 0, sy = col === WHITE ? s.y : 0;
    c.globalAlpha = a;
    if (rot || w < 0) {
      c.save(); c.translate(x, y); c.rotate(rot);
      if (w < 0) { c.scale(-1, 1); w = -w; }
      c.drawImage(source, sx, sy, s.w, s.h, -w / 2, -h / 2, w, h);
      c.restore();
    } else c.drawImage(source, sx, sy, s.w, s.h, x - w / 2, y - h / 2, w, h);
    c.globalAlpha = 1;
  };

  /** Залитый прямоугольник (без поворота) по левому верхнему углу. */
  R.rect = function (x, y, w, h, col, a) {
    R.spr(G.atlas.sprites.white, x + w / 2, y + h / 2, w, h, 0, col, a === undefined ? 1 : a, 0);
  };

  const sectorCoordinates = { u0: -1, v0: -1, u1: 1, v1: 1 };
  R.sector = function (x, y, radius, angle, arc, color, alpha) {
    if (R.mode === 'webgl2') {
      // The negative flash value selects the analytic mask and carries the half-angle.
      R.spr(sectorCoordinates, x, y, radius * 2, radius * 2, angle, color, alpha, -1 - arc / 2);
      return;
    }
    if(R.cullSprites&&whollyOutside(x,y,radius*2,radius*2,0)){R.culled++;return;}
    const c = R.ctx;
    c.beginPath();
    c.moveTo(x, y);
    c.arc(x, y, radius, angle - arc / 2, angle + arc / 2);
    c.closePath();
    c.fillStyle = color.css;
    c.globalAlpha = alpha;
    c.fill();
    c.globalAlpha = 1;
  };

  /** Линия от (x0, y0) до (x1, y1) заданной толщины. */
  R.line = function (x0, y0, x1, y1, wd, col, a, add) {
    const dx = x1 - x0, dy = y1 - y0, len = Math.sqrt(dx * dx + dy * dy);
    if (len < 0.5) return;
    if (add) R.blend(true);
    R.spr(G.atlas.sprites.line, (x0 + x1) / 2, (y0 + y1) / 2, len, wd, Math.atan2(dy, dx), col, a, 0);
    if (add) R.blend(false);
  };

  /** Число из цифр-спрайтов (числа урона). */
  R.number = function (str, x, y, size, col, a) {
    const A = G.atlas.sprites, cw = size * 0.62;
    let px = x - (str.length - 1) * cw / 2;
    for (let i = 0; i < str.length; i++) {
      const s = A['d' + str[i]];
      if (s) R.spr(s, px, y, size * 0.65, size, 0, col, a, 0);
      px += cw;
    }
  };
})();
