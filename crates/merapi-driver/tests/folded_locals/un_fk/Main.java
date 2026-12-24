package un_fk;
import java.util.function.*;
public class Main { static final boolean D = true; static int n; static int e(int k) { n += k; return k; }
 static final int SF = D ? 5 : e(1); static final String SS = D ? "k" : null; final long L = D ? 'a' : e(2); static final byte B = D ? 3 : (byte) e(1);
 static Object m(int x, String s, Integer w) { final int k = true ? 3 : x; final long l = D ? 4 : x; final String t = D ? "c" : s; final double d = true ? 9 : 9.9 + x; final char c = D ? 'c' : (char) x; final Integer i = D ? 5 : w; final boolean b = D ? true : x > 1; final byte y = (byte) (D ? 300 : x);
  final int q = D ? (false ? x : 7) : x; final int r = (D ? 1 : x) + (D ? 2 : x); final int v; v = D ? 8 : x; final var z = D ? 6 : x; IntSupplier f = () -> k + q + z; Supplier<String> g = () -> t + k + d; class In { int h() { return k + (D ? 1 : k) + q; } }
  int u = x; u += D ? 2 : x; u <<= D ? 1 : x; long o = D ? 1 : 2L; float p = D ? 1 : 2f; short j = D ? 5 : (short) x; int[] a = { D ? 1 : x, D ? e(1) : 2 }; if (D ? false : x > 1) u++; while (D ? u < 9 : true) u++; for (; !D ? true : u < 12; ) u++;
  switch (D ? 2 : x) { case 2 -> u++; default -> u--; } String sw = switch (D ? "a" : s) { case "a" -> "A" + (D ? 1 : x); default -> D ? "x" : s; }; Object ob = D ? 1 : 2.0; Object oc = D ? 'a' : 98; Object od = D ? (Object) 1 : "s"; double dd = -(D ? 1 : 2.5); boolean nb = !(D ? false : b);
  try { u += D ? 1 : e(4); } finally { u += D ? 1 : 0; } do { u++; } while (D ? false : x > 1); u = D ? u++ : x; u = (D ? u : x) + (int) (D ? 2.9 : x); s = (D ? "q" : s) + (D ? 'z' : 1) + (D ? 1L : x);
  return "" + k + l + t + d + c + i + b + y + q + r + v + z + f.getAsInt() + g.get() + new In().h() + u + o + p + j + a[0] + a[1] + sw + ob + oc + od + dd + nb + s; }
 static int lab(int x) { switch (x) { case D ? 1 : 2: return 1; case D ? 5 : 6: return 2; default: return 3; } }
 public static void main(String[] a) { System.out.println(m(4, "s", 9)); System.out.println(SF + SS + new Main().L + B + n + lab(1) + lab(5)); }
}
