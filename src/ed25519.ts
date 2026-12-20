/*
 * Ed25519 signature checking in plain JavaScript (RFC 8032), for devices whose browser engine can't
 * check Ed25519 itself (an older Android System WebView). Only verifies; slow-ish but it runs once per
 * update check. SHA-512 comes from the browser.
 */

const P = 2n ** 255n - 19n;
const L = 2n ** 252n + 27742317777372353535851937790883648493n;
const mod = (a: bigint, m = P) => ((a % m) + m) % m;
function pow(b: bigint, e: bigint, m = P) {
  let r = 1n;
  b = mod(b, m);
  while (e > 0n) {
    if (e & 1n) r = (r * b) % m;
    b = (b * b) % m;
    e >>= 1n;
  }
  return r;
}
const inv = (a: bigint) => pow(a, P - 2n);
const D = mod(-121665n * inv(121666n));
const D2 = mod(2n * D);
const SQRT_M1 = pow(2n, (P - 1n) / 4n);

type Pt = [bigint, bigint, bigint, bigint]; // extended coordinates X, Y, Z, T
const ZERO: Pt = [0n, 1n, 1n, 0n];
const BASE: Pt = (() => {
  const x = 15112221349535400772501151409588531511454012693041857206046113283949847762202n;
  const y = 46316835694926478169428394003475163141307993866256225615783033603165251855960n;
  return [x, y, 1n, mod(x * y)];
})();

function add([X1, Y1, Z1, T1]: Pt, [X2, Y2, Z2, T2]: Pt): Pt {
  const A = mod((Y1 - X1) * (Y2 - X2));
  const B = mod((Y1 + X1) * (Y2 + X2));
  const C = mod(T1 * D2 * T2);
  const Dd = mod(2n * Z1 * Z2);
  const E = B - A, F = Dd - C, G = Dd + C, H = B + A;
  return [mod(E * F), mod(G * H), mod(F * G), mod(E * H)];
}

function mul(s: bigint, p: Pt): Pt {
  let r = ZERO;
  while (s > 0n) {
    if (s & 1n) r = add(r, p);
    p = add(p, p);
    s >>= 1n;
  }
  return r;
}

const le = (b: Uint8Array) => b.reduceRight((n, x) => (n << 8n) | BigInt(x), 0n);

function decode(b: Uint8Array): Pt | null {
  const sign = b[31] >> 7;
  const c = b.slice();
  c[31] &= 0x7f;
  const y = le(c);
  if (y >= P) return null;
  const y2 = mod(y * y);
  const x2 = mod((y2 - 1n) * inv(D * y2 + 1n));
  let x = pow(x2, (P + 3n) / 8n);
  if (mod(x * x - x2) !== 0n) x = mod(x * SQRT_M1);
  if (mod(x * x - x2) !== 0n) return null;
  if (Number(x & 1n) !== sign) x = mod(-x);
  return [x, y, 1n, mod(x * y)];
}

function encode([X, Y, Z]: Pt): string {
  const zi = inv(Z);
  const x = mod(X * zi), y = mod(Y * zi);
  let n = y | ((x & 1n) << 255n);
  let s = '';
  for (let i = 0; i < 32; i++) (s += String.fromCharCode(Number(n & 255n))), (n >>= 8n);
  return s;
}

/** True when `sig` is `pub`'s Ed25519 signature of `msg`. */
export async function ed25519Verify(pub: Uint8Array, sig: Uint8Array, msg: Uint8Array): Promise<boolean> {
  if (pub.length !== 32 || sig.length !== 64) return false;
  const A = decode(pub), R = decode(sig.slice(0, 32));
  const S = le(sig.slice(32));
  if (!A || !R || S >= L) return false;
  const h = new Uint8Array(await crypto.subtle.digest('SHA-512', new Uint8Array([...sig.slice(0, 32), ...pub, ...msg])));
  const k = mod(le(h), L);
  return encode(mul(S, BASE)) === encode(add(R, mul(k, A)));
}
