package statement_values;
class A { int f; byte b; static long sl; static int sf; short[] sa; char c; A in;
 static int l1(byte a) { return (char) ++a; } static int l2(byte a) { return a++; } static int l3(byte a) { return a += 1; } static int l4(byte a, long l) { return (int) (a += l); } static int l5(char a) { return a--; }
 int f1() { return f += f++; } int f2(long l) { return f += l; } int f3() { return this.f -= --this.f; } int f4() { return in.f += in.f++; } int f5(int p) { return p += p++; } int f6(long p) { return (int) (p *= p--); } int f7(A o) { return o.f += (o.f = 3); } int f8(A o) { return in.f += f++; } void f9(int p) { p += (p += 1); } int fa(int x) { return sa[x] += sa[x]++; }
 long s1() { return 5L >>> 63L; } long s2() { return 5L >>> 63; } long s3() { return 5L << 3L; } long s4() { return 5L >> 3L; } int s5() { return 5 >>> 3L; } int s6() { return 5 << 3L; } long s7() { return 5L << 3; } static final long K = 5L >>> 2L; static final long K2 = 5L << 2L;
 static boolean g() { return true; }
 static int w1(String s, int q) { return q + switch (s) { case "a" -> { try { g(); } finally { g(); } yield 1; } default -> 2; }; }
 static int w2(String s) { if (switch (s) { case "a" -> { try { g(); } finally { g(); } yield true; } default -> false; }) return 1; return 2; }
 static int w3(int s, String q) { return q.length() + switch (s) { case 1 -> { try { g(); } finally { g(); } yield 1; } default -> 2; }; }
 enum E { A, B } static int w4(E s, int q) { return q + switch (s) { case A -> { try { g(); } finally { g(); } yield 1; } case B -> 2; }; }
 static int w5(Object s, int q) { return q + switch (s) { case Integer i when i > 2 -> { try { g(); } finally { g(); } yield 1; } default -> 2; }; }
 static char c1(int k, boolean b) { return switch (k) { case 1 -> 'a'; default -> (char) (b ? 1 : 2); }; } static boolean c2(int k, boolean b) { return (boolean) switch (k) { case 1 -> false; case 2 -> true; default -> b; }; }
 static int c3(int k, boolean b) { if (switch (k) { case 1 -> false; case 2 -> true; default -> b; }) return 1; return 2; } static boolean c4(int k, boolean b) { boolean z = !switch (k) { case 1 -> false; default -> b; }; return z; }
 }
