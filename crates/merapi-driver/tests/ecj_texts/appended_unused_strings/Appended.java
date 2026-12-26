class Appended { private String f = ""; private static String g; private Object o = ""; private int n; private char c;
 void a() { String s = "a"; s += "b"; }
 void b() { String s = "a"; String z = s += "b"; }
 void c(String p) { p += "b"; }
 void d(String p) { String z = p += 1; }
 void e() { Object s = "a"; s += "b"; }
 void f() { f += "x"; g += 1; o += "z"; n += 1; c += 1; }
 void g() { String s = "a"; s = s + "b"; }
 void h() { char s = 'a'; s += "b".length(); }
 void i() { String s = "a"; s += s; }
 void j() { CharSequence s = "a"; s += "b"; }
 void k() { String s = "a"; for (int i = 0; i < 2; i++) s += i; }
 void l() { Integer s = 1; s += 1; }
 void m() { String s = ""; Runnable r = () -> { String t = ""; t += "x"; }; }
}
