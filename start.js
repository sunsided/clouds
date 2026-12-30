// Runs before the app loads: says what happens, and asks first where the app would be too slow.

const message = document.getElementById('message');
const canvas = document.getElementById('clouds');

// The name of what draws WebGL2, or null if the browser has no WebGL2.
function renderer() {
  const gl = document.createElement('canvas').getContext('webgl2');
  if (!gl) return null;
  const info = gl.getExtension('WEBGL_debug_renderer_info');
  const name = gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER);
  gl.getExtension('WEBGL_lose_context')?.loseContext();
  return String(name);
}

const name = renderer();
if (name === null) {
  message.textContent = 'Your browser cannot show this page: it needs WebGL2.';
  canvas.hidden = true;
  // Never start.
  await new Promise(() => {});
} else if (/swiftshader|llvmpipe|softpipe|software|basic render/i.test(name)) {
  message.textContent = 'Your browser draws without a graphics card. This page would be very '
    + 'slow and could block the browser. ';
  const start = document.createElement('button');
  start.textContent = 'Start anyway';
  message.append(start);
  canvas.hidden = true;
  await new Promise((resolve) => start.addEventListener('click', resolve, { once: true }));
  message.textContent = 'Loading…';
  canvas.hidden = false;
}

export default () => ({
  // The first picture covers the message. Screen readers must not find it below.
  onSuccess: () => message.setAttribute('aria-hidden', 'true'),
  onFailure: () => {
    message.textContent = 'The page could not start. Reload it to try again.';
    canvas.hidden = true;
  },
});
