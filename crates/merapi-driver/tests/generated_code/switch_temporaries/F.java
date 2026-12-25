package switch_temporaries;
import java.util.function.*; class F { static Object L = ""; static boolean g() { return true; } static int k; enum E { A, B }
 static int a(int x, E e) { switch (e) { case A: { int q = 1; } default: synchronized (L) { return x; } } }
 static int b(int x, E e) { return switch (e) { case A -> { int q = 90; yield q; } default -> { synchronized (L) { k++; } yield 1; } }; }
 static int c(int x, E e) { return switch (e) { case A -> 90; default -> { synchronized (L) { k++; } yield 1; } }; }
 static int d(String s) { return switch (s) { case "a" -> { int[] z = { 1 }; yield z[0]; } default -> { try { k++; } finally { g(); } yield 1; } }; }
 static int e(int s) { int r = 0; switch (s) { case 1: int u = 2; r = u; case 2: String t = "x"; switch (t) { case "a": r++; } } return r; }
 static void f(Object o) { Object q = switch (o) { case String s -> s; default -> 2; }; if (o instanceof String z && z.length() > 1) k++; synchronized (L) { k++; } }
 static int h(int x) { int y = switch (x) { case 1 -> switch (x + 1) { case 2 -> { try { yield 4; } finally { k++; } } default -> 5; }; default -> 6; }; return y; }
 static boolean i(int x, boolean b) { return b && switch (x) { case 1 -> { try { yield true; } finally { k++; } } default -> false; }; }
 static int j(int x) { return ((IntSupplier) () -> { synchronized (L) { return switch (x) { case 1 -> { try { yield 4; } finally { k++; } } default -> 1; }; } }).getAsInt(); }
 static int l(int x) { while (g() && switch (x) { case 1 -> { try { yield true; } finally { k++; } } default -> false; }) { int p = 1; k += p; } return 1; }
 static Object n(boolean b) { return (true ? (Object) "null" : 1) == null ? 1 : 2; } static Object o(double d) { return "" + ((false ? 1 : "null") == null ? 2 : -32.0); } }
