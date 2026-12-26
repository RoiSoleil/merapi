class Kinds { private String f = ""; private static String g; private Object o = ""; private int n; private Integer w = 1; private Kinds me; private Long[] arr; String pub;
 Kinds() { String s = "c"; s += 1; } { String s = "i"; s += 1; } static { String s = "st"; s += 1; }
 void a(String[] l) { for (String s : l) s += "x"; for (String t = ""; ; t += 1) { } }
 void b() { new Object() { void q() { String s = "an"; s += 1; } }; class L { void q() { String s = "lo"; s += 1; } } }
 void c(Object x) { if (x instanceof String s) s += 1; }
 void d() { try { } catch (RuntimeException e) { e = null; } String a = "", b = ""; a += 1; b += 2; int i = 0; i += 1; }
 void f(int p) { String s = ""; s += 1; int q = p++; }
 void g() { f += 1; g += 1; this.o += "1"; me.n += 1; w += 1; w++; me.me.f += 1; }
 void h() { String s; s = ""; s += 1; final String t; t = "a"; }
 void i() { var s = ""; s += 1; Object o = ""; o += ""; String u = ""; String v = u += u += 1; }
 void j(String p) { String q = ""; q += p; q += q; } void k() { String s = ""; s += 1; s += 2; String z = s; } void l() { String s = ""; Object z = s += 1; boolean b = (s += 1) == null; }
}
