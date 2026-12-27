/** {@link #f} */
class Linked { int f; static int g; void t() { g++; } static void st() { } void o(int x) { g++; }
 /** {@link #t} */ void a() { g++; }
 /** {@link #t()} */ void b() { g++; }
 /** @see #t() */ void c() { g++; }
 /** @see #t */ void d() { g++; }
 /** {@link #f} */ void e() { g++; }
 /** {@link #st} */ void h() { g++; }
 /** {@link #st()} */ void i() { g++; }
 /** {@link Linked#t} */ void j() { g++; }
 /** {@link Linked#t()} */ void k() { g++; }
 /** {@link #o} */ void l() { g++; }
 /** {@link #o(int)} */ void m() { g++; }
 /** {@link #o(long)} */ void n() { g++; }
 /** {@link #hashCode} */ void p() { g++; }
 /** {@link #nope} */ void q() { g++; }
 /** {@code #t} #t {@linkplain #t} */ void r() { g++; }
 /** {@value #f} */ void s() { g++; }
 /** @throws Error {@link #t} */ void u() { g++; }
 /** {@link #l} {@link #a() label
   * x} */ void v() { g++; }
 /* {@link #t} */ void w() { g++; }
 /** {@link
   * #t} */ void x() { g++; }
 class In { /** {@link #t} */ void ia() { } }
}
