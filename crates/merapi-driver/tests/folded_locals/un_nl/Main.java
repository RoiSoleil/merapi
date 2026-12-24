package un_nl;
public class Main { static final boolean D = true; static <T> T id(T t) { return t; } static Object f = D ? null : "s"; static void v(Object... a) { System.out.print(a == null ? "N" : "A"); } static void o(Object a) { System.out.print("O"); } static void o(String a) { System.out.print("S"); }
 static String m(String s, Object x, boolean b, int[] a) { String t = D ? null : s; t = (D ? null : s) + "a" + (!D ? s : null) + (D ? (D ? null : s) : s) + (D ? null : new Object() { }); t += D ? null : s; if (s == (D ? null : s)) t += 1; if ((D ? null : x) != x) t += 2; if ((D ? null : x) == null) t += 3; while (x == (D ? null : x)) { x = "q"; t += 4; }
  int[] c = D ? null : a; Integer i = D ? null : 1; Object z = b ? (D ? null : s) : (D ? "k" : null); for (int k = 0; k < 2; k++) { z = D ? null : z; if (z != null) t += 5; } String w = b ? s : D ? null : s; String u; if (b) u = D ? null : s; else u = "y"; o((D ? null : s)); v(D ? null : a); v((Object[]) (D ? null : x)); Runnable r = D ? null : () -> { }; boolean e = id(D ? null : s) == (D ? null : "a"); String q = (String) (D ? null : x); char[] h = D ? null : new char[1]; synchronized (D ? "l" : null) { t += e; }
  return t + z + w + u + r + q + c + i + h + switchy(b); }
 static String switchy(boolean b) { return b ? D ? null : "a" : "c"; }
 public static void main(String[] a) { System.out.println(m("s", null, true, null)); System.out.println(m(null, 1, false, new int[0]) + f); }
}
